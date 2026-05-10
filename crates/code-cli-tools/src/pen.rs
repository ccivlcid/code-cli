//! `Pen` tool: drives the bundled pen-pwa dashboard.
//!
//! The tool wraps a lazily-started [`code_cli_pen_server::PenServerHandle`].
//! The first action that needs the dashboard binds the axum server on the
//! configured port and returns the handle; subsequent calls reuse it.
//!
//! All actions are routed through the in-process API
//! ([`code_cli_pen_server::api`]); no HTTP roundtrip on this hot path.
//!
//! Action surface (selected via the `"action"` field in the input JSON):
//!
//! | action     | required fields                  | optional fields |
//! |------------|----------------------------------|-----------------|
//! | `health`   | (none)                           | (none)          |
//! | `rpc`      | `command`                        | `args`          |
//! | `open_jsx` | `path`                           | `projectRoot`   |
//! | `save_jsx` | `content`                        | `path`          |
//! | `save_png` | `contentBase64`, `path`          | (none)          |
//!
//! Errors from the dashboard (browser disconnect, RPC timeout, invalid
//! path, etc.) are surfaced as `ToolResult::error(...)` so the model
//! can decide whether to retry or escalate.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::OnceCell;

use code_cli_pen_server::{
    HealthStatus, OpenJsxOutcome, PenServerConfig, PenServerHandle, serve as serve_pen,
};

use crate::traits::{Tool, ToolContext, ToolResult};

/// Lazy holder for the pen-server. Cloning is cheap (`Arc::clone`); the
/// server itself is shared via `OnceCell` and started on first need.
#[derive(Clone)]
pub struct PenHandle {
    slot: Arc<OnceCell<PenServerHandle>>,
    config: PenServerConfig,
}

impl PenHandle {
    pub fn new(config: PenServerConfig) -> Self {
        Self {
            slot: Arc::new(OnceCell::new()),
            config,
        }
    }

    /// Process-wide singleton. The TUI slash command pre-warms the
    /// server through this; the registered `PenTool` reads the same
    /// `OnceCell` so the bind happens at most once even when both
    /// paths race.
    ///
    /// Returns a clone (cheap because every field is `Arc`-shared); never
    /// returns an `&'static` reference because consumers can hold the
    /// clone past the singleton's lifetime without issue.
    pub fn shared() -> PenHandle {
        static GLOBAL: OnceLock<PenHandle> = OnceLock::new();
        GLOBAL
            .get_or_init(|| PenHandle::new(PenServerConfig::default()))
            .clone()
    }

    /// Trigger the lazy server bind without keeping a reference. The
    /// slash command calls this from a `tokio::spawn` so the model's
    /// first `Pen` action (and the deferred browser open) see a
    /// listener already on `9515` instead of racing the model.
    pub async fn warmup(&self) -> Result<(), String> {
        self.get_or_init().await.map(|_| ())
    }

    /// Pre-bind URL derived from the configured host/port. Cheap (no
    /// async, no lock) so the slash command can render the dashboard
    /// URL in the *first* status message — before warmup completes —
    /// and stay consistent with whatever bind address the server
    /// actually picks up. After bind, [`Self::bound_url`] returns the
    /// real listener address (which may differ when `port = 0`).
    pub fn configured_url(&self) -> String {
        format!("http://{}:{}", self.config.host, self.config.port)
    }

    /// Bound URL once the server is up; falls back to
    /// [`Self::configured_url`] until then. Useful for `port = 0`
    /// (OS-assigned) test setups and for prompts handed to the model
    /// after warmup, which must point at the actual listener.
    pub async fn bound_url(&self) -> String {
        match self.slot.get() {
            Some(h) => h.url(),
            None => self.configured_url(),
        }
    }

    /// Snapshot the dashboard's `/health` payload. Returns `status:"ok"`
    /// with a token only after the browser PWA has registered over WS.
    /// Errors only when the pen-server itself failed to bind.
    pub async fn probe_health(&self) -> Result<HealthStatus, String> {
        let h = self.get_or_init().await?;
        Ok(h.health().await)
    }

    /// Push-based wait for the browser PWA to finish its `register`
    /// handshake. Resolves `Some(token)` the moment the dashboard becomes
    /// usable, or `None` after `timeout`. Errors only when the pen-server
    /// itself failed to bind.
    ///
    /// Replaces a tight `probe_health` poll loop in the `/pen-edit` prep
    /// pipeline so we don't pay a fixed-interval latency penalty on warm
    /// starts.
    pub async fn wait_for_client(
        &self,
        timeout: std::time::Duration,
    ) -> Result<Option<String>, String> {
        let h = self.get_or_init().await?;
        Ok(h.wait_for_client_registered(timeout).await)
    }

    /// In-process `/ai/open-jsx` for trusted Rust callers. The `/pen-edit`
    /// prep pipeline calls this directly so the model never has to
    /// remember a binding step.
    ///
    /// `initial_content` is the deferred-save seed: when the file does
    /// not yet exist on disk, this string is what the dashboard receives
    /// as the document content, and the disk write is deferred to the
    /// first `save_jsx`. Pass `None` for legacy "file must already exist"
    /// behavior.
    pub async fn open_jsx(
        &self,
        path: &str,
        project_root: Option<&str>,
        workspace_root: Option<&Path>,
        initial_content: Option<&str>,
    ) -> Result<OpenJsxOutcome, String> {
        let h = self.get_or_init().await?;
        h.open_jsx(path, project_root, workspace_root, initial_content)
            .await
            .map_err(|e| e.to_string())
    }

    /// Subscribe to bearer-token rotations issued by the running
    /// pen-server. Each value the receiver yields is the new token to
    /// install into any environment that captured the previous one
    /// (e.g. the `CODE_CLI_PEN_TOKEN` env var consumed by managed CLI
    /// subprocesses). The receiver does **not** replay the initial
    /// token — `/pen-edit`'s prep pipeline already captures it via
    /// `wait_for_client`, and a long-lived background task pairs that
    /// with this subscription to cover both the first edge and every
    /// subsequent reconnect.
    ///
    /// Returns `Err` only when the pen-server itself failed to bind.
    pub async fn subscribe_token_changes(
        &self,
    ) -> Result<tokio::sync::broadcast::Receiver<String>, String> {
        let h = self.get_or_init().await?;
        Ok(h.subscribe_token_changes())
    }

    /// Push the bearer token into the process environment so child
    /// processes (e.g. the managed CLI subprocess that drives `/pen-edit`
    /// for `provider_mode = "cli"`) inherit it as `$CODE_CLI_PEN_TOKEN`.
    ///
    /// Why this lives on `PenHandle` rather than the calling slash command:
    /// the token lifecycle (issuance on PWA register, rotation on reload)
    /// is owned by the pen-server, so the CLI-subprocess seam belongs next
    /// to the rest of the server-facing API instead of leaking into the
    /// TUI command file. Idempotent: re-calling with a fresh token simply
    /// overwrites the previous value.
    ///
    /// SAFETY: setenv is the OS-recommended way to push an env var to
    /// child processes. On Windows `SetEnvironmentVariableW` is
    /// thread-safe. On Unix the race window is benign here: nothing else
    /// in this binary mutates env at runtime, and the worst case is a
    /// concurrent read of an unrelated key returning a stale value for
    /// one tick.
    ///
    /// Also ensures a process-wide watcher is running that re-installs
    /// the env var every time the pen-server rotates the bearer token
    /// (e.g. on a PWA reconnect). Without that watcher, a stale
    /// `CODE_CLI_PEN_TOKEN` would keep a long-running CLI subprocess
    /// authenticating with the previous token after the server already
    /// switched to a fresh one — every `/rpc` would 401 silently.
    pub fn install_subprocess_token(&self, token: &str) {
        unsafe {
            std::env::set_var("CODE_CLI_PEN_TOKEN", token);
        }
        self.spawn_token_watcher_once();
    }

    /// Spawn the rotation watcher exactly once per process. Subsequent
    /// calls are no-ops (`std::sync::Once`). Detached on the current
    /// tokio runtime; lives for the lifetime of the binary.
    fn spawn_token_watcher_once(&self) {
        static STARTED: std::sync::Once = std::sync::Once::new();
        let handle = self.clone();
        STARTED.call_once(|| {
            tokio::spawn(async move {
                let mut rx = match handle.subscribe_token_changes().await {
                    Ok(rx) => rx,
                    Err(err) => {
                        tracing::warn!(
                            "pen token watcher: subscribe failed ({err}); rotation \
                             updates will be missed for this process"
                        );
                        return;
                    }
                };
                loop {
                    match rx.recv().await {
                        Ok(new_token) => unsafe {
                            std::env::set_var("CODE_CLI_PEN_TOKEN", &new_token);
                        },
                        // Lagged just means we missed a few rotations because
                        // the channel buffer overflowed; the latest one is
                        // still ahead, so keep going.
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        // Server dropped the broadcaster — nothing to watch.
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        });
    }

    /// Lazily start the pen-server (binds the configured port) and
    /// return a reference to the live handle. Subsequent calls return
    /// the same handle without rebinding.
    async fn get_or_init(&self) -> Result<&PenServerHandle, String> {
        self.slot
            .get_or_try_init(|| async {
                serve_pen(self.config.clone())
                    .await
                    .map_err(|e| format!("pen-server bind failed: {e}"))
            })
            .await
    }
}

impl Default for PenHandle {
    fn default() -> Self {
        Self::new(PenServerConfig::default())
    }
}

/// Pen tool exposing [`PenHandle`] as a code-cli `Tool`.
pub struct PenTool {
    handle: PenHandle,
}

impl PenTool {
    pub fn new(handle: PenHandle) -> Self {
        Self { handle }
    }
}

impl Default for PenTool {
    fn default() -> Self {
        Self::new(PenHandle::default())
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum PenAction {
    Health,
    Rpc {
        command: String,
        #[serde(default)]
        args: Value,
    },
    OpenJsx {
        path: String,
        #[serde(default, rename = "projectRoot")]
        project_root: Option<String>,
    },
    SaveJsx {
        content: String,
        #[serde(default)]
        path: Option<String>,
    },
    SavePng {
        #[serde(rename = "contentBase64")]
        content_base64: String,
        path: String,
    },
}

#[async_trait]
impl Tool for PenTool {
    fn name(&self) -> &str {
        "Pen"
    }

    fn description(&self) -> &str {
        "pen-pwa design dashboard.\n\
         \n\
         Use to drive the browser canvas (open .jsx files, save edits, send RPC \
         commands). For non-trivial operations the dashboard PWA must be open in a \
         browser at the pen-server URL (default http://127.0.0.1:9515).\n\
         \n\
         action=health   probe connection state.\n\
         action=rpc      forward a request to the dashboard. Wire body becomes \
         {type:request, id, command, args}.\n\
         action=open_jsx bind a .jsx file as the current document.\n\
         action=save_jsx persist canvas-serialised JSX to disk; uses the most \
         recently opened path when `path` is omitted.\n\
         action=save_png decode `contentBase64` and write a .png file to `path` — \
         used at the end of /pen-edit to persist `export_image` screenshots \
         without forcing the model to shell out to a base64 decoder."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["health", "rpc", "open_jsx", "save_jsx", "save_png"],
                    "description": "Which dashboard operation to perform."
                },
                "command": {
                    "type": "string",
                    "description": "(rpc) pen-pwa RPC command, e.g. 'tool' or 'render'."
                },
                "args": {
                    "description": "(rpc) Arguments forwarded to the dashboard verbatim."
                },
                "path": {
                    "type": "string",
                    "description": "(open_jsx | save_jsx | save_png) Absolute or cwd-relative target path. Optional for save_jsx (defaults to the most recently opened file); required for save_png."
                },
                "projectRoot": {
                    "type": "string",
                    "description": "(open_jsx) Project root recorded alongside the opened file."
                },
                "content": {
                    "type": "string",
                    "description": "(save_jsx) JSX content to write to disk."
                },
                "contentBase64": {
                    "type": "string",
                    "description": "(save_png) Base64-encoded PNG bytes, typically the `result.base64` returned by `export_image`."
                }
            },
            "required": ["action"]
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> ToolResult {
        let action: PenAction = match serde_json::from_value(input) {
            Ok(a) => a,
            Err(e) => return ToolResult::error(format!("invalid Pen input: {e}")),
        };
        let handle = match self.handle.get_or_init().await {
            Ok(h) => h,
            Err(e) => return ToolResult::error(e),
        };
        // ctx.cwd is the active session's project root. Pass it as the
        // workspace boundary so prompt-injected open_jsx/save_jsx can't
        // read or write outside the user's project tree.
        dispatch(handle, action, &ctx.cwd).await
    }
}

async fn dispatch(
    handle: &PenServerHandle,
    action: PenAction,
    workspace_root: &Path,
) -> ToolResult {
    match action {
        PenAction::Health => {
            let h = handle.health().await;
            json_text(&json!({
                "status": h.status,
                "token": h.token,
                "url": handle.url(),
            }))
        }
        PenAction::Rpc { command, args } => {
            let body = json!({"command": command, "args": args});
            match handle.rpc(body).await {
                Ok(payload) => json_text(&payload),
                Err(e) => ToolResult::error(format!("Pen.rpc: {e}")),
            }
        }
        PenAction::OpenJsx { path, project_root } => {
            // Model-facing `Pen{action:open_jsx}` keeps strict
            // "must already exist" semantics — deferred-save seeding is
            // the `/pen-edit` prep pipeline's contract, not the model's.
            match handle
                .open_jsx(&path, project_root.as_deref(), Some(workspace_root), None)
                .await
            {
                Ok(out) => json_text(&json!({
                    "ok": true,
                    "path": out.path.display().to_string(),
                    "bytes": out.bytes,
                    "rootId": out.root_id,
                })),
                Err(e) => ToolResult::error(format!("Pen.open_jsx: {e}")),
            }
        }
        PenAction::SaveJsx { content, path } => {
            match handle
                .save_jsx(&content, path.as_deref(), Some(workspace_root))
                .await
            {
                Ok(out) => json_text(&json!({
                    "ok": true,
                    "path": out.path.display().to_string(),
                    "bytes": out.bytes,
                })),
                Err(e) => ToolResult::error(format!("Pen.save_jsx: {e}")),
            }
        }
        PenAction::SavePng {
            content_base64,
            path,
        } => {
            match handle
                .save_png(&content_base64, &path, Some(workspace_root))
                .await
            {
                Ok(out) => json_text(&json!({
                    "ok": true,
                    "path": out.path.display().to_string(),
                    "bytes": out.bytes,
                })),
                Err(e) => ToolResult::error(format!("Pen.save_png: {e}")),
            }
        }
    }
}

fn json_text(value: &Value) -> ToolResult {
    match serde_json::to_string(value) {
        Ok(s) => ToolResult::text(s),
        Err(e) => ToolResult::error(format!("Pen: failed to serialise result: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    use crate::PermissionMode;
    use crate::permissions::ApprovalMode;

    fn ctx() -> ToolContext {
        ToolContext {
            cwd: std::env::temp_dir(),
            session_id: "test-session".to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: vec![],
            disabled_tools: vec![],
            allowed_tools: None,
            read_files: vec![],
            turn_id: None,
            approval_mode: ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        }
    }

    fn ephemeral() -> PenServerConfig {
        PenServerConfig {
            port: 0,
            rpc_timeout: Duration::from_millis(200),
            open_jsx_ack_timeout: Duration::from_millis(100),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn health_action_returns_no_app_when_no_browser() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let res = tool.call(json!({"action": "health"}), &ctx()).await;
        assert!(
            !res.is_error(),
            "health should not error: {}",
            res.content()
        );
        let parsed: Value = serde_json::from_str(res.content()).expect("json");
        assert_eq!(parsed["status"], "no_app");
        let url = parsed["url"].as_str().unwrap_or_default();
        assert!(url.starts_with("http://127.0.0.1:"), "url: {url}");
    }

    #[tokio::test]
    async fn rpc_action_returns_not_connected_error_when_no_browser() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let res = tool
            .call(
                json!({"action": "rpc", "command": "render", "args": {}}),
                &ctx(),
            )
            .await;
        assert!(res.is_error(), "expected error, got: {}", res.content());
        assert!(
            res.content().contains("not connected"),
            "error should mention disconnect: {}",
            res.content()
        );
    }

    #[tokio::test]
    async fn save_jsx_writes_explicit_path_without_browser() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("design.jsx");
        let res = tool
            .call(
                json!({
                    "action": "save_jsx",
                    "content": "<x/>",
                    "path": path.display().to_string(),
                }),
                &ctx(),
            )
            .await;
        assert!(!res.is_error(), "{}", res.content());
        let on_disk = std::fs::read_to_string(&path).expect("read written file");
        assert_eq!(on_disk, "<x/>");
    }

    #[tokio::test]
    async fn save_jsx_rejects_non_jsx_extension() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let res = tool
            .call(
                json!({
                    "action": "save_jsx",
                    "content": "x",
                    "path": "/abs/file.txt",
                }),
                &ctx(),
            )
            .await;
        assert!(res.is_error());
        assert!(res.content().contains(".jsx"));
    }

    #[tokio::test]
    async fn invalid_action_returns_input_error() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let res = tool.call(json!({"action": "bogus"}), &ctx()).await;
        assert!(res.is_error());
        assert!(res.content().contains("invalid Pen input"));
    }

    #[tokio::test]
    async fn pen_handle_clones_share_the_same_server_instance() {
        let h1 = PenHandle::new(ephemeral());
        let h2 = h1.clone();
        let s1 = h1.get_or_init().await.expect("init 1");
        let s2 = h2.get_or_init().await.expect("init 2");
        // Same listener address means the same OnceCell payload.
        assert_eq!(s1.addr, s2.addr);
        let _ = (s1, s2);
        // Drop both refs implicitly when test ends; server stops via drop.
        let _ = PathBuf::from(""); // silence unused import warning if any
    }

    #[tokio::test]
    async fn save_png_writes_decoded_bytes_without_browser() {
        // ctx.cwd is the workspace root; TempDir under it satisfies the
        // boundary check.
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let dir = tempfile::TempDir::new_in(std::env::temp_dir()).unwrap();
        let path = dir.path().join("design.png");
        // 3 bytes of zero — base64("\x00\x00\x00") == "AAAA".
        let res = tool
            .call(
                json!({
                    "action": "save_png",
                    "contentBase64": "AAAA",
                    "path": path.display().to_string(),
                }),
                &ctx(),
            )
            .await;
        assert!(!res.is_error(), "{}", res.content());
        let on_disk = std::fs::read(&path).expect("read written file");
        assert_eq!(on_disk, vec![0u8, 0, 0]);
    }

    #[tokio::test]
    async fn save_png_rejects_non_png_extension() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let res = tool
            .call(
                json!({
                    "action": "save_png",
                    "contentBase64": "AAAA",
                    "path": "/abs/file.jpg",
                }),
                &ctx(),
            )
            .await;
        assert!(res.is_error());
        assert!(res.content().contains(".png"));
    }

    #[tokio::test]
    async fn save_png_rejects_invalid_base64() {
        let tool = PenTool::new(PenHandle::new(ephemeral()));
        let dir = tempfile::TempDir::new_in(std::env::temp_dir()).unwrap();
        let path = dir.path().join("design.png");
        let res = tool
            .call(
                json!({
                    "action": "save_png",
                    "contentBase64": "not !!! valid base64 !!!",
                    "path": path.display().to_string(),
                }),
                &ctx(),
            )
            .await;
        assert!(res.is_error());
        assert!(res.content().contains("base64"));
    }
}
