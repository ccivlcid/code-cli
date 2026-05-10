use crate::types::StreamEvent;

use super::super::telemetry::{
    CliParserState, ExternalToolResult, ExternalToolStart, push_external_tool_result,
    push_external_tool_start,
};
use super::super::telemetry_value::{
    build_external_tool_start, external_tool_content, external_tool_is_error,
    external_tool_summary, text_field_any, tool_kind,
};

pub(in crate::cli) fn push_codex_external_tool_event(
    event_type: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) -> bool {
    if let Some(start) = codex_external_tool_start(event_type, json) {
        push_external_tool_start(events, state, start);
        return true;
    }
    if let Some(result) = codex_external_tool_result(event_type, json) {
        push_external_tool_result(events, state, result);
        return true;
    }
    false
}

fn codex_external_tool_start(
    event_type: &str,
    json: &serde_json::Value,
) -> Option<ExternalToolStart> {
    if !is_codex_tool_start_event(event_type, json) {
        return None;
    }
    let item = codex_item(json);
    build_external_tool_start(json, item)
}

fn codex_external_tool_result(
    event_type: &str,
    json: &serde_json::Value,
) -> Option<ExternalToolResult> {
    if !is_codex_tool_result_event(event_type, json) {
        return None;
    }
    let item = codex_item(json);
    let start = build_external_tool_start(json, item)?;
    let content = external_tool_content(json, item);
    let summary = external_tool_summary(json, item, &content);
    Some(ExternalToolResult {
        start,
        summary,
        content,
        is_error: external_tool_is_error(json, item),
    })
}

fn is_codex_tool_start_event(event_type: &str, json: &serde_json::Value) -> bool {
    let ty = event_type.to_ascii_lowercase();
    ty.contains("exec_command_begin")
        || ty.contains("command_begin")
        || ty.contains("tool_call.started")
        || ty.contains("tool.started")
        || (ty == "item.started" && codex_item_looks_like_tool(json))
}

fn is_codex_tool_result_event(event_type: &str, json: &serde_json::Value) -> bool {
    let ty = event_type.to_ascii_lowercase();
    ty.contains("exec_command_end")
        || ty.contains("command_end")
        || ty.contains("tool_call.completed")
        || ty.contains("tool.completed")
        || (ty == "item.completed" && codex_item_looks_like_tool(json))
}

fn codex_item_looks_like_tool(json: &serde_json::Value) -> bool {
    let item = codex_item(json);
    tool_kind(item).as_deref().is_some_and(is_codex_tool_kind)
        || tool_kind(json).as_deref().is_some_and(is_codex_tool_kind)
        || text_field_any(item, &["command", "cmd", "path", "file_path"]).is_some()
        || text_field_any(json, &["command", "cmd", "path", "file_path"]).is_some()
}

fn is_codex_tool_kind(kind: &str) -> bool {
    kind.contains("tool")
        || kind.contains("exec")
        || kind.contains("command")
        || kind.contains("shell")
        || kind.contains("read")
        || kind.contains("grep")
        || kind.contains("search")
        || kind.contains("glob")
        || kind.contains("write")
        || kind.contains("edit")
        || kind.contains("patch")
}

fn codex_item(json: &serde_json::Value) -> &serde_json::Value {
    json.get("item").unwrap_or(json)
}
