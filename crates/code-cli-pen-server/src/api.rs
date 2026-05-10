//! In-process pen-server API.
//!
//! Each function takes `&SharedState` directly so callers can drive the
//! server without going through HTTP. The HTTP layer (`http.rs`,
//! `ai_jsx.rs`) is a thin adapter on top of these.
//!
//! Speed notes (carried from Phase 1.3):
//! - `state.browser` (`RwLock`) is held only long enough to clone the
//!   outbound `mpsc::Sender` and the registration token.
//! - `state.pending` (`std::sync::Mutex`) is acquired sync; never held
//!   across `.await`.
//! - JSON request body is mutated in place (one parse, two field
//!   inserts, one serialise).

use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::error::{OpenJsxOutcome, PenError, SaveJsxOutcome, SavePngOutcome};
use crate::state::{PendingResult, SharedState};

/// Forward an RPC body to the connected browser and await the matching
/// response. The body must be a JSON object — `type` and `id` are added
/// by this function before the frame leaves the wire.
///
/// Errors:
/// - [`PenError::NotConnected`] — no browser registered.
/// - [`PenError::InvalidBody`] — body is not a JSON object.
/// - [`PenError::Disconnected`] — browser dropped while we were waiting
///   for the matching response (or the outbound channel was closed
///   before we could send).
/// - [`PenError::BrowserError`] — browser replied with `ok: false`.
/// - [`PenError::Timeout`] — `state.rpc_timeout` elapsed.
pub async fn rpc(state: &SharedState, mut body: Value) -> Result<Value, PenError> {
    // Pre-flight: reject backend code (Java/JSP/SQL) embedded in render()
    // payloads before the dashboard ever sees them. See `render_guard.rs`
    // for the rationale and patterns. Runs before the connection check
    // so a malformed prompt that would otherwise hit the dashboard fails
    // loud and early.
    if let Err(reason) = crate::render_guard::validate_rpc_body(&body) {
        return Err(PenError::InvalidBody(reason));
    }
    // Reshape `batch_update.operations` from the caller-friendly array
    // form to the PWA's JSON-encoded-string contract. Idempotent — a
    // body that already matches the contract passes through unchanged.
    crate::render_guard::normalize_rpc_body(&mut body);

    let outbound = {
        let guard = state.browser.read().await;
        match guard.as_ref() {
            Some(b) if b.token.is_some() => b.outbound.clone(),
            _ => return Err(PenError::NotConnected),
        }
    };

    let Some(obj) = body.as_object_mut() else {
        return Err(PenError::InvalidBody("expected JSON object".to_string()));
    };
    let id = uuid::Uuid::new_v4().to_string();
    obj.insert("type".to_string(), json!("request"));
    obj.insert("id".to_string(), json!(&id));

    let (tx, rx) = oneshot::channel::<PendingResult>();
    state.insert_pending(id.clone(), tx);

    if outbound.send(body.to_string()).is_err() {
        let _ = state.take_pending(&id);
        return Err(PenError::Disconnected);
    }

    match tokio::time::timeout(state.rpc_timeout, rx).await {
        Ok(Ok(Ok(payload))) => Ok(payload),
        Ok(Ok(Err(reason))) => Err(classify_pending_error(reason)),
        Ok(Err(_recv_err)) => Err(PenError::Disconnected),
        Err(_elapsed) => {
            let _ = state.take_pending(&id);
            Err(PenError::Timeout {
                timeout: state.rpc_timeout,
            })
        }
    }
}

/// Read a `.jsx` file off disk, ask the browser to bind it as the
/// current document, and return the new root id (when the dashboard
/// acks within [`SharedState::open_jsx_ack_timeout`]).
///
/// `workspace_root`, when provided, restricts the resolved path to be
/// inside that directory. The model-facing `Pen` tool passes the active
/// `ToolContext.cwd` so prompt injection cannot cause code-cli to read
/// files outside the user's project.
///
/// `initial_content` enables deferred-save mode used by the `/pen-edit`
/// prep pipeline: when the file does not yet exist, this string becomes
/// the document `content` sent to the dashboard. Disk write is deferred
/// to the first `save_jsx` (Ctrl+S). Pass `None` for the legacy "must
/// already exist" semantics that `/ai/open-jsx` HTTP callers rely on.
pub async fn open_jsx(
    state: &SharedState,
    raw_path: &str,
    project_root: Option<&str>,
    workspace_root: Option<&Path>,
    initial_content: Option<&str>,
) -> Result<OpenJsxOutcome, PenError> {
    let abs = validate_jsx_path(Some(raw_path), true)?;
    if let Some(root) = workspace_root {
        enforce_within(&abs, root)?;
    }
    let content = match tokio::fs::read_to_string(&abs).await {
        Ok(c) => c,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => match initial_content {
            Some(seed) => seed.to_string(),
            None => return Err(PenError::Read(err.to_string())),
        },
        Err(err) => return Err(PenError::Read(err.to_string())),
    };

    let outbound = {
        let guard = state.browser.read().await;
        match guard.as_ref() {
            Some(b) => b.outbound.clone(),
            None => return Err(PenError::NotConnected),
        }
    };

    if let Some(root) = project_root {
        state.record_project_root(PathBuf::from(root)).await;
    }
    state.record_jsx_path(abs.clone()).await;

    let id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = oneshot::channel::<PendingResult>();
    state.insert_pending(id.clone(), tx);

    let frame = json!({
        "type": "command",
        "id": id,
        "action": "load-jsx",
        "path": abs.display().to_string(),
        "content": content,
    });
    if outbound.send(frame.to_string()).is_err() {
        let _ = state.take_pending(&id);
        return Err(PenError::Disconnected);
    }

    let bytes = content.len();
    let root_id = match tokio::time::timeout(state.open_jsx_ack_timeout, rx).await {
        Ok(Ok(Ok(payload))) => extract_root_id(&payload),
        _ => {
            // Timeout / sender drop / browser-reported error — drop the
            // pending entry so a late ack doesn't leak; return rootId=None.
            let _ = state.take_pending(&id);
            None
        }
    };

    Ok(OpenJsxOutcome {
        path: abs,
        bytes,
        root_id,
    })
}

/// Persist `content` to a `.jsx` file. When `path_override` is `None`,
/// the most recently bound path (set by [`open_jsx`]) is used.
///
/// `workspace_root`, when provided, restricts the resolved path to be
/// inside that directory. Without this, prompt injection could cause
/// `save_jsx` to write `.jsx` files anywhere on disk — the model-facing
/// path passes `ToolContext.cwd` to keep writes inside the project.
pub async fn save_jsx(
    state: &SharedState,
    content: &str,
    path_override: Option<&str>,
    workspace_root: Option<&Path>,
) -> Result<SaveJsxOutcome, PenError> {
    let raw_path = match path_override {
        Some(p) => p.to_string(),
        None => match state.recorded_jsx_path().await {
            Some(p) => p.display().to_string(),
            None => {
                return Err(PenError::InvalidPath(
                    "no bound .jsx path. Open a file first via open_jsx.".to_string(),
                ));
            }
        },
    };
    let abs = validate_jsx_path(Some(&raw_path), true)?;
    if let Some(root) = workspace_root {
        enforce_within(&abs, root)?;
    }
    tokio::fs::write(&abs, content)
        .await
        .map_err(|err| PenError::Write(err.to_string()))?;
    state.record_jsx_path(abs.clone()).await;
    Ok(SaveJsxOutcome {
        path: abs,
        bytes: content.len(),
    })
}

/// Decode `content_base64` and write the bytes to a `.png` path.
/// Used by the `/pen-edit` completion phase: `export_image` returns a
/// base64 payload, and writing it server-side removes the only step
/// that previously required platform-specific shell tools
/// (`base64 -d` / `certutil -decode`) on the model side.
///
/// `workspace_root`, when provided, prevents prompt injection from
/// dropping PNGs outside the user's project tree.
pub async fn save_png(
    state: &SharedState,
    content_base64: &str,
    raw_path: &str,
    workspace_root: Option<&Path>,
) -> Result<SavePngOutcome, PenError> {
    use base64::Engine as _;

    let abs = validate_path_with_ext(Some(raw_path), "png")?;
    if let Some(root) = workspace_root {
        enforce_within(&abs, root)?;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(content_base64.trim())
        .map_err(|e| PenError::InvalidBody(format!("invalid base64 PNG content: {e}")))?;
    if let Some(parent) = abs.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| PenError::Write(format!("create_dir_all: {err}")))?;
    }
    tokio::fs::write(&abs, &bytes)
        .await
        .map_err(|err| PenError::Write(err.to_string()))?;
    // Re-record nothing: PNG saves are leaf artifacts, not the
    // canonical bound document. The most-recent `.jsx` path stays
    // whatever `open_jsx` last set it to.
    let _ = state;
    Ok(SavePngOutcome {
        path: abs,
        bytes: bytes.len(),
    })
}

/// Reject paths that fall outside `workspace_root`.
///
/// The check is lexical: both paths are normalised (absolute, with `.`
/// and `..` collapsed) and compared with `starts_with`. We deliberately
/// do **not** call `canonicalize` here because save_jsx targets often
/// don't exist yet, and partial canonicalisation introduces TOCTOU
/// pitfalls. Callers that need symlink-safe behaviour must validate at
/// open time, when the file exists.
pub fn enforce_within(path: &Path, workspace_root: &Path) -> Result<(), PenError> {
    let abs_root = if workspace_root.is_absolute() {
        workspace_root.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_default()
            .join(workspace_root)
    };
    let normalized_root = lexical_normalize(&abs_root);
    let normalized_path = lexical_normalize(path);
    if normalized_path.starts_with(&normalized_root) {
        Ok(())
    } else {
        Err(PenError::InvalidPath(format!(
            "path escapes workspace root: {} is not under {}",
            normalized_path.display(),
            normalized_root.display(),
        )))
    }
}

/// Normalize and validate a `.jsx` path. Mirrors upstream's
/// `validateJsxPath`:
/// - Path must be a non-empty string.
/// - No null byte (blocks `\0` injection that older fs APIs mishandled).
/// - Relative paths resolve against the server's cwd.
/// - When `require_jsx_ext` is set, the extension must be `.jsx`
///   (case-insensitive).
pub fn validate_jsx_path(raw: Option<&str>, require_jsx_ext: bool) -> Result<PathBuf, PenError> {
    if require_jsx_ext {
        validate_path_with_ext(raw, "jsx")
    } else {
        validate_path_no_ext(raw)
    }
}

/// Normalize + extension-check a path. Shared between `.jsx` and
/// `.png` save flows. Extension comparison is case-insensitive so
/// `.JSX`/`.PNG` are accepted as written.
pub fn validate_path_with_ext(raw: Option<&str>, expected_ext: &str) -> Result<PathBuf, PenError> {
    let normalized = validate_path_no_ext(raw)?;
    let ext = normalized
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    if ext.as_deref() != Some(expected_ext) {
        return Err(PenError::InvalidPath(format!(
            "path must end with .{expected_ext}"
        )));
    }
    Ok(normalized)
}

/// Normalize a path without extension restrictions. Empty + null-byte
/// rejection live here so every caller picks them up automatically.
fn validate_path_no_ext(raw: Option<&str>) -> Result<PathBuf, PenError> {
    let raw = raw.unwrap_or("");
    if raw.is_empty() {
        return Err(PenError::InvalidPath("path is required".to_string()));
    }
    if raw.contains('\0') {
        return Err(PenError::InvalidPath("invalid path".to_string()));
    }
    let candidate = Path::new(raw);
    let absolute = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(candidate)
    };
    Ok(lexical_normalize(&absolute))
}

fn lexical_normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in p.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

fn extract_root_id(payload: &Value) -> Option<String> {
    payload
        .get("result")
        .and_then(|r| r.get("rootId"))
        .and_then(|v| v.as_str())
        .map(String::from)
}

/// Map a pending-error string back into the structured [`PenError`].
/// `reject_all_pending` only emits "Browser disconnected" / "Browser
/// reconnected"; any other string is treated as a browser-reported RPC
/// error.
fn classify_pending_error(reason: String) -> PenError {
    let lc = reason.to_lowercase();
    if lc.contains("disconnect") || lc.contains("reconnect") {
        PenError::Disconnected
    } else {
        PenError::BrowserError(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_rejects_empty_path() {
        assert!(matches!(
            validate_jsx_path(None, true),
            Err(PenError::InvalidPath(_))
        ));
        assert!(matches!(
            validate_jsx_path(Some(""), true),
            Err(PenError::InvalidPath(_))
        ));
    }

    #[test]
    fn validate_rejects_null_byte() {
        assert!(matches!(
            validate_jsx_path(Some("a\0b.jsx"), true),
            Err(PenError::InvalidPath(_))
        ));
    }

    #[test]
    fn validate_requires_jsx_extension() {
        let Err(PenError::InvalidPath(msg)) = validate_jsx_path(Some("/abs/file.txt"), true) else {
            panic!("expected InvalidPath");
        };
        assert!(msg.contains(".jsx"));
    }

    #[test]
    fn validate_accepts_jsx_case_insensitive() {
        let p = validate_jsx_path(Some("/abs/file.JSX"), true).expect("ok");
        assert!(p.to_string_lossy().ends_with("file.JSX"));
    }

    #[test]
    fn validate_resolves_relative_paths_against_cwd() {
        let p = validate_jsx_path(Some("relative.jsx"), true).expect("ok");
        assert!(p.is_absolute(), "{p:?}");
        assert!(p.ends_with("relative.jsx"));
    }

    #[test]
    fn validate_drops_curdir_and_parentdir_components() {
        let p = validate_jsx_path(Some("/abs/foo/./../bar.jsx"), true).expect("ok");
        let s = p.to_string_lossy().replace('\\', "/");
        assert!(s.ends_with("/abs/bar.jsx"), "{s}");
    }

    #[test]
    fn classify_pending_error_disconnect_strings_become_disconnected() {
        assert!(matches!(
            classify_pending_error("Browser disconnected".into()),
            PenError::Disconnected,
        ));
        assert!(matches!(
            classify_pending_error("Browser reconnected".into()),
            PenError::Disconnected,
        ));
    }

    #[test]
    fn classify_pending_error_other_strings_become_browser_error() {
        let PenError::BrowserError(msg) = classify_pending_error("tool blew up".into()) else {
            panic!("expected BrowserError");
        };
        assert_eq!(msg, "tool blew up");
    }

    #[test]
    fn enforce_within_accepts_paths_under_root() {
        let root = std::env::temp_dir();
        let inside = root.join("project").join("design.jsx");
        assert!(enforce_within(&inside, &root).is_ok());
    }

    #[test]
    fn enforce_within_rejects_paths_outside_root() {
        let root = std::env::temp_dir().join("project");
        // Sibling: same parent as `root` but a different leaf.
        let outside = std::env::temp_dir().join("elsewhere").join("design.jsx");
        let err = enforce_within(&outside, &root).expect_err("must reject sibling");
        match err {
            PenError::InvalidPath(msg) => {
                assert!(
                    msg.contains("escapes workspace root"),
                    "unexpected message: {msg}"
                );
            }
            other => panic!("expected InvalidPath, got {other:?}"),
        }
    }

    #[test]
    fn enforce_within_rejects_parent_traversal_even_after_lexical_normalization() {
        let root = std::env::temp_dir().join("project");
        // `<root>/sub/../../escape.jsx` lexically normalises to
        // `<temp>/escape.jsx`, which is outside <root>.
        let trap = root.join("sub").join("..").join("..").join("escape.jsx");
        assert!(enforce_within(&trap, &root).is_err());
    }

    #[test]
    fn validate_path_with_ext_rejects_wrong_extension() {
        let Err(PenError::InvalidPath(msg)) = validate_path_with_ext(Some("/abs/file.jpg"), "png")
        else {
            panic!("expected InvalidPath");
        };
        assert!(msg.contains(".png"));
    }

    #[test]
    fn validate_path_with_ext_accepts_png_case_insensitive() {
        let p = validate_path_with_ext(Some("/abs/screen.PNG"), "png").expect("ok");
        assert!(p.to_string_lossy().ends_with("screen.PNG"));
    }

    #[tokio::test]
    async fn save_png_writes_decoded_bytes_to_disk() {
        use base64::Engine as _;

        let state = std::sync::Arc::new(crate::state::SharedState::default());
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("design.png");
        // 1x1 transparent PNG (smallest valid PNG, ~67 bytes when decoded).
        let raw: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
        let outcome = save_png(&state, &b64, &path.display().to_string(), Some(dir.path()))
            .await
            .expect("save_png ok");
        assert_eq!(outcome.bytes, raw.len());
        let on_disk = tokio::fs::read(&path).await.expect("read");
        assert_eq!(on_disk, raw);
    }

    #[tokio::test]
    async fn save_png_rejects_non_png_path() {
        let state = std::sync::Arc::new(crate::state::SharedState::default());
        let err = save_png(&state, "AAAA", "/abs/screen.jpg", None)
            .await
            .expect_err("must reject jpg");
        match err {
            PenError::InvalidPath(msg) => assert!(msg.contains(".png")),
            other => panic!("expected InvalidPath, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn save_png_rejects_invalid_base64() {
        let state = std::sync::Arc::new(crate::state::SharedState::default());
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("design.png");
        let err = save_png(
            &state,
            "this is !!! not valid base64 !!!",
            &path.display().to_string(),
            None,
        )
        .await
        .expect_err("must reject");
        assert!(matches!(err, PenError::InvalidBody(_)), "{err:?}");
    }

    #[tokio::test]
    async fn save_png_enforces_workspace_root() {
        use base64::Engine as _;

        let state = std::sync::Arc::new(crate::state::SharedState::default());
        let root = tempfile::TempDir::new().unwrap();
        let outside = std::env::temp_dir().join("escape-test").join("design.png");
        let b64 = base64::engine::general_purpose::STANDARD.encode([0u8; 4]);
        let err = save_png(
            &state,
            &b64,
            &outside.display().to_string(),
            Some(root.path()),
        )
        .await
        .expect_err("must reject path outside workspace");
        match err {
            PenError::InvalidPath(msg) => assert!(msg.contains("escapes workspace root")),
            other => panic!("expected InvalidPath, got {other:?}"),
        }
    }
}
