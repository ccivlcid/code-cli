use crate::types::StreamEvent;

use super::super::telemetry::{
    CliParserState, ExternalToolResult, ExternalToolStart, push_external_tool_result,
    push_external_tool_start,
};
use super::super::telemetry_value::{
    build_external_tool_start, external_tool_content, external_tool_is_error,
    external_tool_summary, find_nested_key,
};

pub(in crate::cli) fn push_gemini_external_tool_event(
    event_type: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) -> bool {
    if let Some(start) = gemini_external_tool_start(event_type, json) {
        push_external_tool_start(events, state, start);
        return true;
    }
    if let Some(result) = gemini_external_tool_result(event_type, json) {
        push_external_tool_result(events, state, result);
        return true;
    }
    false
}

fn gemini_external_tool_start(
    event_type: &str,
    json: &serde_json::Value,
) -> Option<ExternalToolStart> {
    let call = gemini_call_node(event_type, json)?;
    build_external_tool_start(json, call)
}

fn gemini_external_tool_result(
    event_type: &str,
    json: &serde_json::Value,
) -> Option<ExternalToolResult> {
    let response = gemini_response_node(event_type, json)?;
    let start = build_external_tool_start(json, response)?;
    let content = external_tool_content(json, response);
    Some(ExternalToolResult {
        start,
        summary: external_tool_summary(json, response, &content),
        content,
        is_error: external_tool_is_error(json, response),
    })
}

fn gemini_call_node<'a>(
    event_type: &str,
    json: &'a serde_json::Value,
) -> Option<&'a serde_json::Value> {
    find_nested_key(json, &["functionCall", "function_call", "tool_call"]).or_else(|| {
        let ty = event_type.to_ascii_lowercase();
        (ty.contains("function_call") || ty.contains("tool_call")).then_some(json)
    })
}

fn gemini_response_node<'a>(
    event_type: &str,
    json: &'a serde_json::Value,
) -> Option<&'a serde_json::Value> {
    find_nested_key(
        json,
        &[
            "functionResponse",
            "function_response",
            "tool_response",
            "tool_result",
        ],
    )
    .or_else(|| {
        let ty = event_type.to_ascii_lowercase();
        (ty.contains("function_response")
            || ty.contains("tool_response")
            || ty.contains("tool_result"))
        .then_some(json)
    })
}
