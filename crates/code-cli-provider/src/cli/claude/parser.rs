use crate::types::StreamEvent;

use super::super::telemetry::{
    CliParserState, ExternalToolResult, ExternalToolStart, push_optional_result,
    push_optional_start,
};
use super::super::telemetry_value::{
    content_field_any, external_tool_is_error, first_summary_line, text_field_any,
};

pub(in crate::cli) fn push_claude_external_tool_block(
    block: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) -> bool {
    match block.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "tool_use" => push_optional_start(events, state, claude_external_tool_start(block)),
        "tool_result" => push_optional_result(events, state, claude_external_tool_result(block)),
        _ => false,
    }
}

fn claude_external_tool_start(block: &serde_json::Value) -> Option<ExternalToolStart> {
    let id = text_field_any(block, &["id"])?;
    let name = text_field_any(block, &["name"]).unwrap_or_else(|| "ClaudeTool".to_string());
    let input = block
        .get("input")
        .cloned()
        .unwrap_or_else(|| serde_json::Value::Object(Default::default()));
    Some(ExternalToolStart { id, name, input })
}

fn claude_external_tool_result(block: &serde_json::Value) -> Option<ExternalToolResult> {
    let id = text_field_any(block, &["tool_use_id", "id"])?;
    let content = content_field_any(block, &["content", "result", "output"]);
    Some(ExternalToolResult {
        start: ExternalToolStart {
            id,
            name: "ClaudeTool".to_string(),
            input: serde_json::Value::Object(Default::default()),
        },
        summary: first_summary_line(content.as_deref().unwrap_or("completed")),
        content: content.unwrap_or_else(|| "completed".to_string()),
        is_error: external_tool_is_error(block, block),
    })
}
