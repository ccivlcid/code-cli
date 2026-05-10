//! Deferred-save JSX stub: path layout + minimal-content template.
//!
//! Stays inside the TUI crate (not pen-server) on purpose. The pen-server
//! is intentionally JSX-agnostic — it only sees opaque bytes — and pushing
//! a default React/JSX template into it would couple the transport layer
//! to one PWA's authoring conventions. Future PWA consumers can register
//! their own stub templates without server changes.

use std::path::{Path, PathBuf};

use super::parse::ScreenType;

/// Compute the per-variant stub path and ensure its parent directory
/// exists. Does **not** write the file — `/pen-edit` defers that to
/// the first Ctrl+S (deferred-save mode), so an aborted session
/// leaves no on-disk residue.
///
/// Path layout: `{cwd}/docs/specs/images/{domain}/{domain}-{variant}.jsx`.
/// Folder = domain (`/pen-edit 공지화면 리스트` and `/pen-edit 공지화면
/// 상세` share `design-{notice-hash}/`); file = variant within the
/// domain (`..-list.jsx`, `..-detail.jsx`). Same domain + same variant
/// would overwrite by default; the conflict picker (Round 14) catches
/// that case in `mod.rs::run` and lets the user choose
/// overwrite-with-backup, new-with-suffix, or cancel.
pub(super) async fn prepare_stub_path(
    cwd: &str,
    domain: &str,
    variant: &str,
) -> Result<PathBuf, String> {
    let stub_path = variant_file_path(cwd, domain, variant);
    if let Some(parent) = stub_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("create_dir_all({}): {e}", parent.display()))?;
    }
    Ok(stub_path)
}

/// Pure sync path computation — no I/O, no parent-dir creation.
/// Used by the conflict picker in `mod.rs::run` to decide whether the
/// target file already exists before kicking off the async prep
/// pipeline.
pub(super) fn variant_file_path(cwd: &str, domain: &str, variant: &str) -> PathBuf {
    Path::new(cwd)
        .join("docs")
        .join("specs")
        .join("images")
        .join(domain)
        .join(format!("{domain}-{variant}.jsx"))
}

/// Find the smallest `N >= 2` such that
/// `{cwd}/docs/specs/images/{domain}/{domain}-{variant}-{N}.jsx` does
/// not exist on disk. Returns the suffixed variant slug (e.g.,
/// `list-2`, `list-3`). Sync `std::fs` because this is called from the
/// TUI event-loop thread — single-stat probes per N, capped at 999 to
/// stay bounded; on the (practically unreachable) overflow we return
/// the current N anyway so the user gets *some* path instead of a panic.
pub(super) fn next_free_variant_suffix(cwd: &str, domain: &str, variant: &str) -> String {
    for n in 2u32..=999 {
        let candidate = format!("{variant}-{n}");
        let path = variant_file_path(cwd, domain, &candidate);
        if !path.exists() {
            return candidate;
        }
    }
    format!("{variant}-overflow")
}

/// Rotate `path` (which the caller has already verified exists) to a
/// sibling `{stem}.bak.jsx`. If a `.bak.jsx` is already there, it is
/// removed first — last-overwrite wins, which mirrors the documented
/// "single backup slot, most recent only" UX. Sync to keep the
/// conflict picker's selection handler simple — file moves are fast.
pub(super) fn rotate_to_backup(path: &Path) -> Result<PathBuf, String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("design");
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let bak = dir.join(format!("{stem}.bak.jsx"));
    if bak.exists() {
        std::fs::remove_file(&bak)
            .map_err(|e| format!("remove existing backup {}: {e}", bak.display()))?;
    }
    std::fs::rename(path, &bak)
        .map_err(|e| format!("rotate {} → {}: {e}", path.display(), bak.display()))?;
    Ok(bak)
}

/// Initial stub content sent to the dashboard via `load-jsx`.
///
/// **Important**: the dashboard's PWA wraps whatever string we send
/// inside a React fragment and feeds the result to sucrase
/// (`packages/core/src/render/render.ts::buildComponent` — literal
/// shape: `return function Component() { return <__Fragment>${stub}</__Fragment> }`).
/// So `stub` must be a **JSX expression**, not a JS module — no
/// `import`, no `export`, no `function ...() { return ... }` wrapping.
/// Module-level code lands inside the fragment as parser-invalid text
/// and the `load-jsx` ack never returns, leaving `rootId = (null)`
/// and cascading into "Unknown tool" RPC failures from the model.
///
/// **Critical canvas-vocab choices** (changed 2026-05-09):
/// - `w={1340}` / `h="hug"` — pen-pwa shorthand props. Raw
///   SceneNode names (`width=`/`height=`) are silently ignored by
///   the renderer per the canonical pen-edit skill, so the previous
///   `width={1024} height={768}` collapsed the page to the default
///   100×100 Frame and the model's section renders piled up there.
/// - `flex="col"` — without this, every child Frame the model adds
///   via `render(parent_id=ROOT_ID, ...)` stacks at (0,0). The
///   resulting screenshot showed page-head, search, toolbar, table,
///   and pagination all overlapping in the top-left corner.
/// - `bg="#ffffff"` — gives the canvas a real background so
///   `export_image` PNGs aren't transparent against the pen-pwa
///   default backdrop.
/// - `1340` width matches the canonical admin layout reference
///   (`docs/CONTEXT_STRATEGY.md`-adjacent pen-pwa skill).
///
/// Once the user designs the page interactively, Ctrl+S serialises
/// the live scene back through `selectionToJSX` — that path produces
/// a full module (`import React; export default function() { ... }`)
/// the model and editor can both read.
pub(super) fn build_minimal_stub_content(_screen: Option<ScreenType>, _idea: &str) -> String {
    "<Frame name=\"page\" w={1340} h=\"hug\" flex=\"col\" bg=\"#ffffff\" />\n".to_string()
}
