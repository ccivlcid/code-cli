use std::collections::HashMap;

use crate::types::StreamEvent;

#[derive(Default)]
pub(super) struct CliParserState {
    external_started: HashMap<String, ExternalToolStart>,
    external_started_order: Vec<String>,
}

#[derive(Clone)]
pub(super) struct ExternalToolStart {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) input: serde_json::Value,
}

pub(super) struct ExternalToolResult {
    pub(super) start: ExternalToolStart,
    pub(super) summary: String,
    pub(super) content: String,
    pub(super) is_error: bool,
}

pub(super) fn push_optional_start(
    events: &mut Vec<StreamEvent>,
    state: &mut CliParserState,
    start: Option<ExternalToolStart>,
) -> bool {
    let Some(start) = start else {
        return false;
    };
    push_external_tool_start(events, state, start);
    true
}

pub(super) fn push_optional_result(
    events: &mut Vec<StreamEvent>,
    state: &mut CliParserState,
    result: Option<ExternalToolResult>,
) -> bool {
    let Some(result) = result else {
        return false;
    };
    push_external_tool_result(events, state, result);
    true
}

pub(super) fn push_external_tool_start(
    events: &mut Vec<StreamEvent>,
    state: &mut CliParserState,
    start: ExternalToolStart,
) {
    let is_new = !state.external_started.contains_key(&start.id);
    if is_new {
        events.push(StreamEvent::ExternalToolStart {
            id: start.id.clone(),
            name: start.name.clone(),
            input: start.input.clone(),
        });
        state.external_started_order.push(start.id.clone());
    }
    state.external_started.insert(start.id.clone(), start);
}

pub(super) fn push_external_tool_result(
    events: &mut Vec<StreamEvent>,
    state: &mut CliParserState,
    result: ExternalToolResult,
) {
    let (start, had_start) = take_started_tool(state, result.start.clone());
    if !had_start && is_uninformative_orphan_result(&start, &result) {
        return;
    }
    if !had_start {
        events.push(StreamEvent::ExternalToolStart {
            id: start.id.clone(),
            name: start.name.clone(),
            input: start.input.clone(),
        });
    }
    events.push(StreamEvent::ExternalToolResult {
        id: start.id,
        name: start.name,
        summary: result.summary,
        content: result.content,
        is_error: result.is_error,
    });
}

fn take_started_tool(
    state: &mut CliParserState,
    fallback: ExternalToolStart,
) -> (ExternalToolStart, bool) {
    if let Some(start) = remove_started_tool(state, &fallback.id) {
        return (start, true);
    }
    if let Some(id) = matching_started_tool_id(state, &fallback)
        && let Some(start) = remove_started_tool(state, &id)
    {
        return (start, true);
    }
    (fallback, false)
}

fn remove_started_tool(state: &mut CliParserState, id: &str) -> Option<ExternalToolStart> {
    let removed = state.external_started.remove(id);
    if removed.is_some() {
        state
            .external_started_order
            .retain(|started_id| started_id != id);
    }
    removed
}

fn matching_started_tool_id(
    state: &CliParserState,
    fallback: &ExternalToolStart,
) -> Option<String> {
    if !is_empty_object(&fallback.input) {
        return None;
    }
    if let Some(id) = state
        .external_started_order
        .iter()
        .find(|id| {
            state
                .external_started
                .get(*id)
                .is_some_and(|start| start.name == fallback.name)
        })
        .cloned()
    {
        return Some(id);
    }
    if is_generic_result_name(&fallback.name) {
        return state.external_started_order.first().cloned();
    }
    None
}

fn is_empty_object(value: &serde_json::Value) -> bool {
    value.as_object().is_some_and(|object| object.is_empty())
}

fn is_generic_result_name(name: &str) -> bool {
    matches!(
        name,
        "tool_result" | "tool_response" | "function_response" | "response"
    )
}

fn is_uninformative_orphan_result(start: &ExternalToolStart, result: &ExternalToolResult) -> bool {
    is_generic_result_name(&start.name)
        && is_empty_object(&start.input)
        && result.summary == "completed"
        && result.content.trim().is_empty()
}
