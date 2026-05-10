//! Render Write/Edit tool inputs into the compact "file-change" card and
//! short result text the messages pane shows after a tool result. Lives
//! beside the tool lifecycle handler since it consumes the tool input.

use super::format_helpers::{first_content_line, format_line_delta, line_count};

pub(super) fn file_change_result_text(input: &serde_json::Value) -> Option<String> {
    let path = input.get("file_path").and_then(|value| value.as_str())?;
    let short = crate::tools_display::short_path(path);
    let old = input.get("old_string").and_then(|value| value.as_str());
    let content = input.get("content").and_then(|value| value.as_str());
    let new = input
        .get("new_string")
        .and_then(|value| value.as_str())
        .or(content);
    let added = new.map(line_count).unwrap_or(0);
    let removed = old.map(line_count).unwrap_or(0);
    let action = if content.is_some() || old == Some("") {
        "created"
    } else {
        "updated"
    };
    let delta = format_line_delta(added, removed);
    if delta.is_empty() {
        Some(format!("{action} {short}"))
    } else {
        Some(format!("{action} {short} ({delta})"))
    }
}

pub(super) fn format_file_change_card(
    tool_name: &str,
    input: &serde_json::Value,
    is_error: bool,
) -> Option<String> {
    if is_error || !matches!(tool_name, "Write" | "Edit") {
        return None;
    }
    let path = input.get("file_path").and_then(|value| value.as_str())?;
    let old = input.get("old_string").and_then(|value| value.as_str());
    let content = input.get("content").and_then(|value| value.as_str());
    let new = input
        .get("new_string")
        .and_then(|value| value.as_str())
        .or(content);
    let added = new.map(line_count).unwrap_or(0);
    let removed = old.map(line_count).unwrap_or(0);
    let action = if tool_name == "Write" || old == Some("") {
        "CREATE"
    } else {
        "MODIFY"
    };
    let delta = format_line_delta(added, removed);
    let op = if action == "CREATE" { "write" } else { "edit" };
    let mut card = if delta.is_empty() {
        format!("[file-change][change:{op}|{path}]{action} {path}\n")
    } else {
        format!("[file-change][change:{op}|{path}]{action} {path} {delta}\n")
    };
    if let Some(preview) = new.and_then(first_content_line) {
        card.push_str(&format!("[file-preview]+ {preview}\n"));
    } else if let Some(preview) = old.and_then(first_content_line) {
        card.push_str(&format!("[file-preview]- {preview}\n"));
    }
    Some(card)
}
