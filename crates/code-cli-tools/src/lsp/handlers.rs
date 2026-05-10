//! Per-operation LSP request handlers.
//!
//! Each `handle_*` issues a single LSP request, decodes the response with
//! the formatters in [`super::format`], and returns a `ToolResult`. They
//! deliberately accept primitives (`uri`, `line`, `char`) instead of the
//! full `LspTool` so they can be unit-tested with a mock connection later.

use serde_json::json;
use std::path::Path;

use crate::lsp_client::{LspConnection, uri_to_path};
use crate::traits::ToolResult;

use super::format::{
    extract_hover_content, format_locations, format_symbols, make_relative, normalize_locations,
};

pub(super) async fn handle_definition(
    conn: &LspConnection,
    uri: &str,
    line: u32,
    char: u32,
    cwd: &Path,
) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": char }
    });

    match conn.request("textDocument/definition", params).await {
        Ok(result) => {
            let locations = normalize_locations(&result);
            if locations.is_empty() {
                return ToolResult::text("No definition found at this position.");
            }
            let formatted = format_locations(&locations, cwd, "Definition");
            ToolResult::text(formatted)
        }
        Err(e) => ToolResult::error(format!("LSP definition request failed: {}", e)),
    }
}

pub(super) async fn handle_references(
    conn: &LspConnection,
    uri: &str,
    line: u32,
    char: u32,
    cwd: &Path,
) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": char },
        "context": { "includeDeclaration": true }
    });

    match conn.request("textDocument/references", params).await {
        Ok(result) => {
            let locations = normalize_locations(&result);
            if locations.is_empty() {
                return ToolResult::text("No references found at this position.");
            }
            let formatted = format_locations(&locations, cwd, "References");
            ToolResult::text(formatted)
        }
        Err(e) => ToolResult::error(format!("LSP references request failed: {}", e)),
    }
}

pub(super) async fn handle_hover(
    conn: &LspConnection,
    uri: &str,
    line: u32,
    char: u32,
) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": char }
    });

    match conn.request("textDocument/hover", params).await {
        Ok(result) => {
            if result.is_null() {
                return ToolResult::text("No hover information at this position.");
            }
            let content = extract_hover_content(&result);
            if content.is_empty() {
                ToolResult::text("No hover information at this position.")
            } else {
                ToolResult::text(content)
            }
        }
        Err(e) => ToolResult::error(format!("LSP hover request failed: {}", e)),
    }
}

pub(super) async fn handle_document_symbols(conn: &LspConnection, uri: &str) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri }
    });

    match conn.request("textDocument/documentSymbol", params).await {
        Ok(result) => {
            if result.is_null() || result.as_array().is_some_and(|a| a.is_empty()) {
                return ToolResult::text("No symbols found in this file.");
            }
            let formatted = format_symbols(&result, 0);
            ToolResult::text(formatted)
        }
        Err(e) => ToolResult::error(format!("LSP documentSymbol request failed: {}", e)),
    }
}

pub(super) async fn handle_prepare_rename(
    conn: &LspConnection,
    uri: &str,
    line: u32,
    char: u32,
) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": char },
    });
    match conn.request("textDocument/prepareRename", params).await {
        Ok(result) => {
            if result.is_null() {
                return ToolResult::text("Position does not support rename here.");
            }
            // Either { range, placeholder } or a plain Range object.
            let placeholder = result
                .get("placeholder")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let range = result.get("range").unwrap_or(&result);
            let start = range.get("start");
            let end = range.get("end");
            let summary = match (start, end, placeholder) {
                (Some(s), Some(e), Some(name)) => format!(
                    "Rename allowed at this position. Symbol: '{}'. Range: line {}:{} → {}:{}.",
                    name,
                    s.get("line").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    s.get("character").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    e.get("line").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    e.get("character").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                ),
                (Some(s), Some(e), None) => format!(
                    "Rename allowed. Range: line {}:{} → {}:{}.",
                    s.get("line").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    s.get("character").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    e.get("line").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                    e.get("character").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                ),
                _ => "Rename allowed at this position.".to_string(),
            };
            ToolResult::text(summary)
        }
        Err(e) => ToolResult::error(format!("LSP prepareRename request failed: {}", e)),
    }
}

pub(super) async fn handle_code_action(
    conn: &LspConnection,
    uri: &str,
    line: u32,
    char: u32,
    end_line: u32,
    end_char: u32,
) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri },
        "range": {
            "start": { "line": line, "character": char },
            "end":   { "line": end_line, "character": end_char }
        },
        "context": { "diagnostics": [] }
    });
    match conn.request("textDocument/codeAction", params).await {
        Ok(result) => {
            let arr = result.as_array().cloned().unwrap_or_default();
            if arr.is_empty() {
                return ToolResult::text("No code actions available at this range.");
            }
            let mut out = format!("Code actions ({}):\n", arr.len());
            for action in arr.iter().take(50) {
                let title = action
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(no title)");
                let kind = action.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                if kind.is_empty() {
                    out.push_str(&format!("- {}\n", title));
                } else {
                    out.push_str(&format!("- [{}] {}\n", kind, title));
                }
            }
            if arr.len() > 50 {
                out.push_str(&format!("... and {} more.\n", arr.len() - 50));
            }
            ToolResult::text(out.trim_end().to_string())
        }
        Err(e) => ToolResult::error(format!("LSP codeAction request failed: {}", e)),
    }
}

pub(super) async fn handle_diagnostics(conn: &LspConnection, uri: &str, cwd: &Path) -> ToolResult {
    let params = json!({
        "textDocument": { "uri": uri }
    });
    // Pull-based diagnostics (LSP 3.17). Servers without support will return
    // an error which we surface so the caller knows to rely on push diagnostics.
    match conn.request("textDocument/diagnostic", params).await {
        Ok(result) => {
            let items = result
                .get("items")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if items.is_empty() {
                return ToolResult::text("No diagnostics for this file.");
            }
            let mut out = format!("Diagnostics ({}):\n", items.len());
            for d in items.iter().take(100) {
                let line = d
                    .get("range")
                    .and_then(|r| r.get("start"))
                    .and_then(|s| s.get("line"))
                    .and_then(|l| l.as_u64())
                    .map(|l| l + 1)
                    .unwrap_or(0);
                let sev = match d.get("severity").and_then(|v| v.as_u64()) {
                    Some(1) => "ERROR",
                    Some(2) => "WARN ",
                    Some(3) => "INFO ",
                    Some(4) => "HINT ",
                    _ => "?    ",
                };
                let msg = d
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(no message)");
                let display = uri_to_path(uri);
                let rel = make_relative(&display, cwd);
                out.push_str(&format!("- [{}] {}:{}: {}\n", sev, rel, line, msg));
            }
            if items.len() > 100 {
                out.push_str(&format!("... and {} more.\n", items.len() - 100));
            }
            ToolResult::text(out.trim_end().to_string())
        }
        Err(e) => ToolResult::error(format!(
            "LSP textDocument/diagnostic failed: {}. (Server may not support pull diagnostics; rely on push diagnostics in editor mode instead.)",
            e
        )),
    }
}
