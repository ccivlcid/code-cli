//! Permission-prompt payload + input-summary formatters.
//!
//! Pure functions: produce the strings + `PermissionPayload` shapes that the
//! TUI renders when the engine pauses for user approval. Kept separate from
//! the permission logic itself so unit tests can exercise the rendering
//! without the async permission gate.

use crate::traits::{PermissionPayload, ToolContext};

/// Build a structured permission payload for tools where the TUI can render
/// a richer view than the default text summary. Returns `None` for tools that
/// don't need it (Bash, Grep, Glob, Read, etc).
pub(super) async fn build_permission_payload(
    tool_name: &str,
    input: &serde_json::Value,
    ctx: &ToolContext,
) -> PermissionPayload {
    match tool_name {
        "Edit" => {
            let path_str = match input.get("file_path").and_then(|v| v.as_str()) {
                Some(p) => p,
                None => return PermissionPayload::None,
            };
            let old = input
                .get("old_string")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let new = input
                .get("new_string")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            PermissionPayload::EditDiff {
                file_path: path_str.to_string(),
                old: old.to_string(),
                new: new.to_string(),
            }
        }
        "Write" => {
            let path_str = match input.get("file_path").and_then(|v| v.as_str()) {
                Some(p) => p,
                None => return PermissionPayload::None,
            };
            let contents = input
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            // Resolve absolute path the same way the Write tool does so we
            // read the right file when previewing an overwrite.
            let absolute = {
                let raw = std::path::Path::new(path_str);
                if raw.is_absolute() {
                    raw.to_path_buf()
                } else {
                    ctx.cwd.join(raw)
                }
            };
            let (previous_contents, is_overwrite) = match tokio::fs::read_to_string(&absolute).await
            {
                Ok(prev) => (prev, true),
                Err(_) => (String::new(), false),
            };
            PermissionPayload::WriteFile {
                file_path: path_str.to_string(),
                contents,
                previous_contents,
                is_overwrite,
            }
        }
        _ => PermissionPayload::None,
    }
}

/// Short summary of tool input for the permission prompt.
pub(super) fn format_input_summary(tool_name: &str, input: &serde_json::Value) -> String {
    match tool_name {
        "Bash" => input
            .get("command")
            .and_then(|v| v.as_str())
            .map(|s| truncate_chars(s, 120))
            .unwrap_or_default(),
        "Read" => file_path(input),
        "Write" => write_summary(input),
        "Edit" => edit_summary(input),
        "Grep" => input
            .get("pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string(),
        "Glob" => input
            .get("pattern")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string(),
        _ => serde_json::to_string(input)
            .unwrap_or_default()
            .chars()
            .take(100)
            .collect(),
    }
}

fn file_path(input: &serde_json::Value) -> String {
    input
        .get("file_path")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string()
}

fn edit_summary(input: &serde_json::Value) -> String {
    let path = file_path(input);
    let old = input
        .get("old_string")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let new = input
        .get("new_string")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let action = if old.is_empty() { "create" } else { "modify" };
    let mut lines = vec![format!("{action}: {path}")];
    if !old.is_empty() {
        lines.push(format!("- {}", preview_line(old)));
    }
    if !new.is_empty() {
        lines.push(format!("+ {}", preview_line(new)));
    }
    lines.join("\n")
}

fn write_summary(input: &serde_json::Value) -> String {
    let path = file_path(input);
    let content = input.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let line_count = content.lines().count();
    let mut lines = vec![format!("write: {path} ({line_count} lines)")];
    if !content.is_empty() {
        lines.push(format!("+ {}", preview_line(content)));
    }
    lines.join("\n")
}

fn preview_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    truncate_chars(line, 90)
}

fn truncate_chars(text: &str, max: usize) -> String {
    let preview: String = text.chars().take(max).collect();
    if preview.chars().count() < text.chars().count() {
        format!("{preview}...")
    } else {
        preview
    }
}
