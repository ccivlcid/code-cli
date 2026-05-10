//! Pure formatters + JSON-extraction helpers shared by the operation
//! handlers.
//!
//! Two contracts: the LSP wire protocol uses 0-based positions, the user-
//! facing tool input/output uses 1-based. `extract_position` /
//! `extract_end_position` convert in (1→0); `extract_location` /
//! `normalize_locations` convert out (0→1) so the rendered location lines
//! match what the user sees in their editor.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::lsp_client::uri_to_path;

pub(super) fn extract_position(input: &Value) -> Option<(u32, u32)> {
    let line = input.get("line")?.as_u64()? as u32;
    let char = input.get("character")?.as_u64()? as u32;
    // Convert 1-based (user) to 0-based (LSP)
    Some((line.saturating_sub(1), char.saturating_sub(1)))
}

/// Extract `endLine`/`endCharacter` (both 1-based input → 0-based LSP).
/// Returns `None` if either is missing — callers fall back to the start
/// position (zero-width range).
pub(super) fn extract_end_position(input: &Value) -> Option<(u32, u32)> {
    let line = input.get("endLine")?.as_u64()? as u32;
    let char = input.get("endCharacter")?.as_u64()? as u32;
    Some((line.saturating_sub(1), char.saturating_sub(1)))
}

pub(super) fn resolve_path(path_str: &str, cwd: &Path) -> PathBuf {
    let p = Path::new(path_str);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

/// Normalize LSP definition/reference results into a flat list of locations.
pub(super) fn normalize_locations(result: &Value) -> Vec<(String, u32, u32)> {
    let mut locations = Vec::new();

    if let Some(arr) = result.as_array() {
        for item in arr {
            if let Some(loc) = extract_location(item) {
                locations.push(loc);
            } else if let Some(link) = extract_location_link(item) {
                locations.push(link);
            }
        }
    } else if let Some(loc) = extract_location(result) {
        locations.push(loc);
    } else if let Some(link) = extract_location_link(result) {
        locations.push(link);
    }

    locations
}

fn extract_location(val: &Value) -> Option<(String, u32, u32)> {
    let uri = val.get("uri")?.as_str()?;
    let range = val.get("range")?;
    let start = range.get("start")?;
    let line = start.get("line")?.as_u64()? as u32;
    let char = start.get("character")?.as_u64()? as u32;
    Some((uri.to_string(), line + 1, char + 1)) // Back to 1-based
}

fn extract_location_link(val: &Value) -> Option<(String, u32, u32)> {
    let uri = val.get("targetUri")?.as_str()?;
    let range = val
        .get("targetSelectionRange")
        .or_else(|| val.get("targetRange"))?;
    let start = range.get("start")?;
    let line = start.get("line")?.as_u64()? as u32;
    let char = start.get("character")?.as_u64()? as u32;
    Some((uri.to_string(), line + 1, char + 1))
}

pub(super) fn format_locations(
    locations: &[(String, u32, u32)],
    cwd: &Path,
    label: &str,
) -> String {
    let mut output = format!(
        "{} ({} result{}):\n",
        label,
        locations.len(),
        if locations.len() == 1 { "" } else { "s" }
    );

    // Group by file
    let mut by_file: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
    for (uri, line, char) in locations {
        by_file.entry(uri.clone()).or_default().push((*line, *char));
    }

    for (uri, positions) in &by_file {
        let path = uri_to_path(uri);
        let display = make_relative(&path, cwd);
        for (line, char) in positions {
            output.push_str(&format!("  {}:{}:{}\n", display, line, char));
        }
    }

    output.trim_end().to_string()
}

pub(super) fn extract_hover_content(result: &Value) -> String {
    if let Some(contents) = result.get("contents") {
        if let Some(s) = contents.as_str() {
            return s.to_string();
        }
        if let Some(obj) = contents.as_object()
            && let Some(value) = obj.get("value").and_then(|v| v.as_str())
        {
            return value.to_string();
        }
        if let Some(arr) = contents.as_array() {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(|item| {
                    if let Some(s) = item.as_str() {
                        Some(s.to_string())
                    } else if let Some(obj) = item.as_object() {
                        obj.get("value").and_then(|v| v.as_str()).map(String::from)
                    } else {
                        None
                    }
                })
                .collect();
            return parts.join("\n\n");
        }
    }
    String::new()
}

pub(super) fn format_symbols(result: &Value, depth: usize) -> String {
    let mut output = String::new();
    let indent = "  ".repeat(depth);

    if let Some(arr) = result.as_array() {
        for symbol in arr {
            let name = symbol.get("name").and_then(|v| v.as_str()).unwrap_or("?");
            let kind = symbol.get("kind").and_then(|v| v.as_u64()).unwrap_or(0);
            let kind_name = symbol_kind_name(kind);

            // Get line number from range or location
            let line = symbol
                .get("range")
                .or_else(|| symbol.get("location").and_then(|l| l.get("range")))
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(|l| l.as_u64())
                .map(|l| l + 1) // 0-based to 1-based
                .unwrap_or(0);

            output.push_str(&format!(
                "{}{}  {} (line {})\n",
                indent, kind_name, name, line
            ));

            // Recurse into children (hierarchical document symbols)
            if let Some(children) = symbol.get("children") {
                output.push_str(&format_symbols(children, depth + 1));
            }
        }
    }

    output
}

pub(super) fn format_workspace_symbols(result: &Value, cwd: &Path) -> String {
    let arr = result.as_array().cloned().unwrap_or_default();
    let mut out = format!("Workspace symbols ({}):\n", arr.len());
    for item in arr.iter().take(100) {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("(unnamed)");
        let kind = item
            .get("kind")
            .and_then(|v| v.as_u64())
            .map(symbol_kind_name)
            .unwrap_or("● Symbol");
        let location = item
            .get("location")
            .or_else(|| item.get("targetSelectionRange"));
        let (file, line) = location
            .and_then(|loc| {
                let uri = loc.get("uri").and_then(|v| v.as_str())?;
                let line = loc
                    .get("range")
                    .and_then(|r| r.get("start"))
                    .and_then(|s| s.get("line"))
                    .and_then(|l| l.as_u64())
                    .unwrap_or(0)
                    + 1;
                Some((make_relative(&uri_to_path(uri), cwd), line))
            })
            .unwrap_or_else(|| (String::from("?"), 0));
        out.push_str(&format!("- {} {} → {}:{}\n", kind, name, file, line));
    }
    if arr.len() > 100 {
        out.push_str(&format!("... and {} more.\n", arr.len() - 100));
    }
    out.trim_end().to_string()
}

fn symbol_kind_name(kind: u64) -> &'static str {
    match kind {
        1 => "📄 File",
        2 => "📦 Module",
        3 => "🔤 Namespace",
        4 => "📦 Package",
        5 => "🏷 Class",
        6 => "⚙ Method",
        7 => "🔧 Property",
        8 => "📌 Field",
        9 => "🔨 Constructor",
        10 => "📋 Enum",
        11 => "🔗 Interface",
        12 => "ƒ Function",
        13 => "📝 Variable",
        14 => "🔢 Constant",
        15 => "📜 String",
        16 => "🔢 Number",
        17 => "☑ Boolean",
        18 => "📦 Array",
        19 => "📦 Object",
        20 => "🔑 Key",
        22 => "📋 Enum Member",
        23 => "🏗 Struct",
        24 => "🎯 Event",
        25 => "⊕ Operator",
        26 => "🧬 Type Parameter",
        _ => "● Symbol",
    }
}

pub(super) fn make_relative(path: &Path, cwd: &Path) -> String {
    path.strip_prefix(cwd)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string_lossy().to_string())
}
