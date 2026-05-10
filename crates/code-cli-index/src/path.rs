//! Canonical relative-path helpers.
//!
//! The graph index keys nodes, edges, and shard filenames by *relative path
//! strings* (e.g. `src/lib.rs`). Across many call sites — parsers, the
//! workspace crawler, the LSP-calls enrichment, and a few user-facing tool
//! outputs — the pattern was always the same five lines:
//!
//! ```text
//! path.strip_prefix(root)
//!     .unwrap_or(path)             // or `?` for strict callers
//!     .to_string_lossy()
//!     .replace('\\', "/")
//! ```
//!
//! Inlining that pattern in 13 places meant a Windows backslash leak in any
//! one of them silently double-indexed files (same file under both
//! `src/foo.rs` and `src\foo.rs` keys). Centralising it here keeps the
//! invariant in a single place.
//!
//! Two flavours match the historical fallback policies:
//! - [`to_canonical_rel`] returns `Option<String>` — the strict form used by
//!   [`crate::lsp_calls`] and TUI mention expansion, where a path outside the
//!   workspace root must be skipped, not stored.
//! - [`to_canonical_rel_or_abs`] always returns `String`, falling back to the
//!   absolute path (still forward-slashed) when the prefix does not match.
//!   Used by every parser and the crawler so an out-of-root file still gets
//!   indexed deterministically.

use std::path::Path;

/// Canonical relative path string with forward-slash separators.
///
/// Returns `None` if `abs` is not under `root`. Use this when an
/// out-of-workspace path must be rejected rather than indexed.
pub fn to_canonical_rel(abs: &Path, root: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    Some(forward_slash(rel))
}

/// Canonical relative path string, falling back to the absolute path string
/// if `abs` is not under `root`.
///
/// In both branches the result uses forward slashes — the fallback path is
/// normalised the same way the relative path would have been so that a
/// downstream `name_index` / `tag_index` key never sees mixed separators.
pub fn to_canonical_rel_or_abs(abs: &Path, root: &Path) -> String {
    match abs.strip_prefix(root) {
        Ok(rel) => forward_slash(rel),
        Err(_) => forward_slash(abs),
    }
}

fn forward_slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn rel_under_root_uses_forward_slashes() {
        let root = PathBuf::from("/repo");
        let abs = PathBuf::from("/repo/src/lib.rs");
        assert_eq!(to_canonical_rel(&abs, &root).as_deref(), Some("src/lib.rs"));
    }

    #[test]
    fn rel_strict_returns_none_when_outside_root() {
        let root = PathBuf::from("/repo");
        let abs = PathBuf::from("/elsewhere/src/lib.rs");
        assert_eq!(to_canonical_rel(&abs, &root), None);
    }

    #[test]
    fn rel_or_abs_falls_back_to_abs_when_outside_root() {
        let root = PathBuf::from("/repo");
        let abs = PathBuf::from("/elsewhere/src/lib.rs");
        // The absolute path is still forward-slashed.
        assert_eq!(
            to_canonical_rel_or_abs(&abs, &root),
            "/elsewhere/src/lib.rs"
        );
    }

    #[test]
    fn rel_or_abs_under_root_drops_prefix() {
        let root = PathBuf::from("/repo");
        let abs = PathBuf::from("/repo/src/lib.rs");
        assert_eq!(to_canonical_rel_or_abs(&abs, &root), "src/lib.rs");
    }

    #[test]
    #[cfg(windows)]
    fn rel_normalises_backslashes_on_windows() {
        // On Windows, Path joins use backslashes by default.
        let root = PathBuf::from(r"C:\repo");
        let abs = PathBuf::from(r"C:\repo\src\lib.rs");
        assert_eq!(
            to_canonical_rel(&abs, &root).as_deref(),
            Some("src/lib.rs"),
            "Windows backslashes must be normalised to forward slashes"
        );
        // And the fallback path also gets normalised:
        let unrelated = PathBuf::from(r"D:\elsewhere\src\lib.rs");
        let s = to_canonical_rel_or_abs(&unrelated, &root);
        assert!(
            !s.contains('\\'),
            "fallback abs path must be forward-slashed; got: {s}"
        );
    }

    /// UNC paths (`\\server\share\...`) are valid Windows roots. The helper
    /// must strip a UNC root prefix correctly and return forward-slashed
    /// relative components — never panic, never leak the leading `\\`.
    #[test]
    #[cfg(windows)]
    fn unc_paths_strip_root_correctly() {
        let root = PathBuf::from(r"\\server\share\repo");
        let abs = PathBuf::from(r"\\server\share\repo\src\lib.rs");
        assert_eq!(
            to_canonical_rel(&abs, &root).as_deref(),
            Some("src/lib.rs"),
            "UNC path under root must yield forward-slashed relative path"
        );

        // A UNC path that does not share the root falls back to a fully
        // forward-slashed absolute string. The previously leading `\\` is
        // turned into `//` — that's the canonical form `Url`-style consumers
        // expect, and matters here because the value goes into hash maps
        // keyed verbatim on the string. Anything that still contains a
        // backslash would re-introduce the double-indexing bug PR A fixes.
        let other = PathBuf::from(r"\\other\share\repo\src\lib.rs");
        let s = to_canonical_rel_or_abs(&other, &root);
        assert!(
            !s.contains('\\'),
            "UNC fallback must be forward-slashed; got: {s}"
        );
    }

    /// Drive-relative paths (`C:foo` is current-dir-on-C:, distinct from
    /// `C:\foo`). The helper must not crash on either form. We do not assert
    /// any particular relative output for the cwd-style form because its
    /// resolution depends on Windows process state — only that no panic
    /// occurs and the result, when present, has no backslashes.
    #[test]
    #[cfg(windows)]
    fn drive_relative_paths_do_not_panic() {
        let root = PathBuf::from(r"C:\repo");
        // The cwd-relative form on drive C:.
        let cwd_relative = PathBuf::from(r"C:foo\bar.rs");
        // strip_prefix will fail (different shape), so we go through the
        // fallback path. The point of the test is that the call returns at
        // all and does not double-introduce backslashes.
        let s = to_canonical_rel_or_abs(&cwd_relative, &root);
        assert!(
            !s.contains('\\'),
            "drive-relative fallback must be forward-slashed; got: {s}"
        );
        assert_eq!(
            to_canonical_rel(&cwd_relative, &root),
            None,
            "drive-relative path is not under root; strict form returns None"
        );
    }

    /// Paths over the historical 260-char Windows MAX_PATH must round-trip
    /// without panicking. Windows 10+ supports long paths via the `\\?\`
    /// prefix; we exercise both the prefixed and unprefixed shapes.
    #[test]
    #[cfg(windows)]
    fn long_paths_do_not_panic() {
        let root = PathBuf::from(r"C:\repo");
        // Build a 280-character path under root.
        let segment = "a".repeat(40);
        let mut abs = root.clone();
        for _ in 0..7 {
            abs.push(&segment);
        }
        abs.push("file.rs");
        let s = to_canonical_rel_or_abs(&abs, &root);
        assert!(
            s.len() > 260,
            "test path should exceed MAX_PATH; got len {}",
            s.len()
        );
        assert!(
            !s.contains('\\'),
            "long path must be forward-slashed; got: {s}"
        );

        // Now with the explicit verbatim prefix — `strip_prefix` still
        // succeeds when both share the prefix.
        let verbatim_root = PathBuf::from(r"\\?\C:\repo");
        let mut verbatim_abs = verbatim_root.clone();
        for _ in 0..7 {
            verbatim_abs.push(&segment);
        }
        verbatim_abs.push("file.rs");
        let s2 = to_canonical_rel(&verbatim_abs, &verbatim_root);
        assert!(
            s2.is_some(),
            "verbatim long path under matching verbatim root must strip; got None"
        );
        assert!(
            !s2.unwrap().contains('\\'),
            "verbatim long path must be forward-slashed"
        );
    }
}
