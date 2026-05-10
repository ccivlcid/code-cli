//! LSP-backed implementation of [`code_cli_index::lsp_calls::ReferenceProvider`].
//!
//! The trait lives in `code-cli-index` (so `code-cli-index` stays free of LSP
//! dependencies); the concrete implementation lives here in `code-cli-tools` (which
//! already owns [`crate::lsp::LspManager`]). `src/main.rs` constructs an
//! `LspReferenceProvider` and hands it to `GraphHandle::enrich_with_calls`.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use code_cli_index::lsp_calls::{RefLocation, ReferenceProvider};

use crate::lsp::LspManager;
use crate::lsp_client::{path_to_uri, uri_to_path};

/// Wraps an [`LspManager`] and implements [`ReferenceProvider`] by issuing
/// `textDocument/references` requests.
pub struct LspReferenceProvider {
    manager: LspManager,
}

impl LspReferenceProvider {
    pub fn new(manager: LspManager) -> Self {
        Self { manager }
    }

    /// Convenience constructor returning a trait-object Arc, which is what
    /// `GraphHandle::enrich_with_calls` expects.
    pub fn into_arc(manager: LspManager) -> Arc<dyn ReferenceProvider> {
        Arc::new(Self::new(manager))
    }
}

#[async_trait]
impl ReferenceProvider for LspReferenceProvider {
    async fn references(&self, file: &Path, line: u32, col: u32) -> Vec<RefLocation> {
        let ext = match file.extension().and_then(|e| e.to_str()) {
            Some(e) => e,
            None => return Vec::new(),
        };

        // No-server-for-extension is expected (e.g. project has no Java LSP
        // configured) and must not surface as an error — return empty.
        let conn = match self.manager.get_or_start_for_extension(ext).await {
            Some(c) => c,
            None => return Vec::new(),
        };

        if let Err(e) = conn.open_file(file).await {
            tracing::debug!(
                "LspReferenceProvider: open_file({}) failed: {e}",
                file.display()
            );
            return Vec::new();
        }

        // Give the server a moment to index the just-opened file. This mirrors
        // the small delay used by `LspTool::call`.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // LSP positions are 0-based; `enrich_calls` passes 1-based lines.
        let zero_based_line = line.saturating_sub(1);
        let zero_based_col = col;

        let params = json!({
            "textDocument": { "uri": path_to_uri(file) },
            "position": { "line": zero_based_line, "character": zero_based_col },
            "context": { "includeDeclaration": false }
        });

        match conn.request("textDocument/references", params).await {
            Ok(value) => normalize_locations(&value),
            Err(e) => {
                tracing::debug!(
                    "LspReferenceProvider: references({}:{}) failed: {e}",
                    file.display(),
                    line
                );
                Vec::new()
            }
        }
    }
}

/// Convert an LSP `Location[]` (or single `Location`) result into the index's
/// `RefLocation` shape with **1-based** line numbers, matching the convention
/// used by `lsp_calls::resolve_caller`.
fn normalize_locations(result: &Value) -> Vec<RefLocation> {
    let mut out = Vec::new();
    if let Some(arr) = result.as_array() {
        for item in arr {
            if let Some(loc) = extract_one(item) {
                out.push(loc);
            }
        }
    } else if let Some(loc) = extract_one(result) {
        out.push(loc);
    }
    out
}

fn extract_one(val: &Value) -> Option<RefLocation> {
    let uri = val
        .get("uri")
        .and_then(|v| v.as_str())
        .or_else(|| val.get("targetUri").and_then(|v| v.as_str()))?;
    let range = val
        .get("range")
        .or_else(|| val.get("targetSelectionRange"))
        .or_else(|| val.get("targetRange"))?;
    let start = range.get("start")?;
    let line0 = start.get("line")?.as_u64()? as u32;
    let col0 = start.get("character")?.as_u64()? as u32;
    Some(RefLocation {
        file: uri_to_path(uri),
        // 0-based → 1-based to match `CodeNode.line` (the field used by
        // `resolve_caller`).
        line: line0 + 1,
        col: col0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_locations_handles_array() {
        let v = json!([
            {
                "uri": "file:///repo/src/lib.rs",
                "range": {
                    "start": { "line": 9, "character": 4 },
                    "end":   { "line": 9, "character": 10 }
                }
            },
            {
                "uri": "file:///repo/src/other.rs",
                "range": {
                    "start": { "line": 24, "character": 0 },
                    "end":   { "line": 24, "character": 6 }
                }
            }
        ]);
        let out = normalize_locations(&v);
        assert_eq!(out.len(), 2);
        // 0-based 9 → 1-based 10.
        assert_eq!(out[0].line, 10);
        assert_eq!(out[0].col, 4);
        assert_eq!(out[1].line, 25);
    }

    #[test]
    fn normalize_locations_handles_single_object() {
        let v = json!({
            "uri": "file:///repo/src/lib.rs",
            "range": {
                "start": { "line": 0, "character": 0 },
                "end":   { "line": 0, "character": 0 }
            }
        });
        let out = normalize_locations(&v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 1);
    }

    #[test]
    fn normalize_locations_handles_locationlink() {
        let v = json!([{
            "targetUri": "file:///repo/src/lib.rs",
            "targetSelectionRange": {
                "start": { "line": 4, "character": 8 },
                "end":   { "line": 4, "character": 12 }
            }
        }]);
        let out = normalize_locations(&v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, 5);
    }

    #[test]
    fn normalize_locations_handles_null_or_empty() {
        let v_empty = json!([]);
        assert!(normalize_locations(&v_empty).is_empty());
        let v_null = json!(null);
        assert!(normalize_locations(&v_null).is_empty());
    }
}
