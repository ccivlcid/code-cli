use crate::types::{StopReason, StreamEvent, TokenUsage};

use super::claude::parser::push_claude_external_tool_block;
use super::codex::parser::push_codex_external_tool_event;
use super::gemini::parser::push_gemini_external_tool_event;
use super::telemetry::CliParserState;

#[cfg(test)]
pub(super) fn parse_cli_json_event(binary: &str, json: &serde_json::Value) -> Vec<StreamEvent> {
    let mut state = CliParserState::default();
    parse_cli_json_event_with_state(binary, json, &mut state)
}

pub(super) fn parse_cli_json_event_with_state(
    binary: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
) -> Vec<StreamEvent> {
    let mut events = rate_limit_events(binary, json);
    let event_type = json.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match binary {
        "claude" => parse_claude_event(event_type, json, state, &mut events),
        "codex" => parse_codex_event(event_type, json, state, &mut events),
        "gemini" => parse_gemini_event(event_type, json, state, &mut events),
        _ => parse_generic_event(json, &mut events),
    }

    events
}

fn rate_limit_events(binary: &str, json: &serde_json::Value) -> Vec<StreamEvent> {
    crate::rate_limit::cli_json(provider_name_for_binary(binary), json)
        .map(StreamEvent::RateLimits)
        .into_iter()
        .collect()
}

fn parse_claude_event(
    event_type: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    match event_type {
        "assistant" => parse_claude_assistant(json, state, events),
        "user" => parse_claude_user(json, state, events),
        "result" => parse_claude_result(json, events),
        _ => {}
    }
}

fn parse_claude_assistant(
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    let Some(msg) = json.get("message") else {
        return;
    };
    if let Some(content) = msg.get("content").and_then(|v| v.as_array()) {
        for block in content {
            parse_claude_content_block(block, state, events);
        }
    }
    if let Some(usage) = msg.get("usage") {
        events.push(StreamEvent::Usage(parse_usage(usage)));
    }
}

fn parse_claude_user(
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    let Some(content) = json
        .get("message")
        .and_then(|message| message.get("content"))
        .and_then(|content| content.as_array())
    else {
        return;
    };
    for block in content {
        parse_claude_content_block(block, state, events);
    }
}

fn parse_claude_content_block(
    block: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    if push_claude_external_tool_block(block, state, events) {
        return;
    }
    if block.get("type").and_then(|v| v.as_str()).unwrap_or("") == "text" {
        push_text_delta(events, block.get("text").and_then(|v| v.as_str()));
    }
}

fn parse_claude_result(json: &serde_json::Value, events: &mut Vec<StreamEvent>) {
    if let Some(usage) = json.get("usage") {
        events.push(StreamEvent::Usage(parse_usage(usage)));
    }
    events.push(StreamEvent::MessageStop {
        stop_reason: claude_stop_reason(json),
    });
}

fn claude_stop_reason(json: &serde_json::Value) -> StopReason {
    match json.get("stop_reason").and_then(|v| v.as_str()) {
        Some("tool_use") => StopReason::ToolUse,
        Some("max_tokens") => StopReason::MaxTokens,
        _ => StopReason::EndTurn,
    }
}

fn parse_codex_event(
    event_type: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    if push_codex_external_tool_event(event_type, json, state, events) {
        return;
    }
    match event_type {
        "turn.completed" => push_codex_turn_completed(json, events),
        _ => {
            if let Some(usage) = usage_from_json(json) {
                events.push(StreamEvent::Usage(usage));
            }
            append_text_candidates(events, json);
        }
    }
}

fn push_codex_turn_completed(json: &serde_json::Value, events: &mut Vec<StreamEvent>) {
    if let Some(usage) = usage_from_json(json) {
        events.push(StreamEvent::Usage(usage));
    }
    append_text_candidates(events, json);
    events.push(StreamEvent::MessageStop {
        stop_reason: StopReason::EndTurn,
    });
}

fn parse_gemini_event(
    event_type: &str,
    json: &serde_json::Value,
    state: &mut CliParserState,
    events: &mut Vec<StreamEvent>,
) {
    if is_reasoning_event(event_type, json) {
        if let Some(usage) = usage_from_json(json) {
            events.push(StreamEvent::Usage(usage));
        }
        return;
    }
    if push_gemini_external_tool_event(event_type, json, state, events) {
        return;
    }
    match event_type {
        "init" => {}
        "message" => push_gemini_message(json, events),
        "result" => push_gemini_result(json, events),
        _ => {
            if let Some(usage) = usage_from_json(json) {
                events.push(StreamEvent::Usage(usage));
            }
            append_text_candidates(events, json);
        }
    }
}

fn is_reasoning_event(event_type: &str, json: &serde_json::Value) -> bool {
    let event_type = event_type.to_ascii_lowercase();
    event_type.contains("thought")
        || event_type.contains("thinking")
        || event_type.contains("reasoning")
        || string_field_matches_reasoning(json, &["kind"])
        || string_field_matches_reasoning(json, &["category"])
        || string_field_matches_reasoning(json, &["segment_type"])
        || string_field_matches_reasoning(json, &["content", "type"])
        || string_field_matches_reasoning(json, &["message", "type"])
}

fn string_field_matches_reasoning(json: &serde_json::Value, path: &[&str]) -> bool {
    let mut value = json;
    for key in path {
        let Some(next) = value.get(*key) else {
            return false;
        };
        value = next;
    }
    let Some(text) = value.as_str() else {
        return false;
    };
    let text = text.to_ascii_lowercase();
    text.contains("thought") || text.contains("thinking") || text.contains("reasoning")
}

fn push_gemini_message(json: &serde_json::Value, events: &mut Vec<StreamEvent>) {
    // gemini stream-json emits a `message` event with role=user that echoes
    // the prompt we just sent on stdin. Only assistant content is the model
    // response.
    if json.get("role").and_then(|v| v.as_str()) != Some("assistant") {
        return;
    }
    if let Some(text) = json.get("content").and_then(|v| v.as_str()) {
        push_non_empty_text(events, text.to_string());
    }
}

fn push_gemini_result(json: &serde_json::Value, events: &mut Vec<StreamEvent>) {
    if let Some(usage) = usage_from_json(json) {
        events.push(StreamEvent::Usage(usage));
    }
    events.push(StreamEvent::MessageStop {
        stop_reason: StopReason::EndTurn,
    });
}

fn parse_generic_event(json: &serde_json::Value, events: &mut Vec<StreamEvent>) {
    push_text_delta(events, json.get("text").and_then(|v| v.as_str()));
    push_text_delta(events, json.get("result").and_then(|v| v.as_str()));
}

fn provider_name_for_binary(binary: &str) -> &str {
    match binary {
        "claude" => "anthropic",
        "codex" => "openai",
        "gemini" => "gemini",
        "agent" => "cursor",
        _ => binary,
    }
}

fn append_text_candidates(events: &mut Vec<StreamEvent>, json: &serde_json::Value) {
    let mut texts = Vec::new();
    collect_direct_text(&mut texts, json);
    collect_nested_content(&mut texts, json);

    texts.dedup();
    for text in texts {
        push_non_empty_text(events, text);
    }
}

fn collect_direct_text(texts: &mut Vec<String>, json: &serde_json::Value) {
    push_text_path(texts, json, &["text"]);
    push_text_path(texts, json, &["delta"]);
    push_text_path(texts, json, &["result"]);
    push_text_path(texts, json, &["message"]);
    push_text_path(texts, json, &["item", "text"]);
    push_text_path(texts, json, &["item", "message", "text"]);
    push_text_path(texts, json, &["item", "delta"]);
}

fn collect_nested_content(texts: &mut Vec<String>, json: &serde_json::Value) {
    collect_content_text(texts, json.get("content"));
    collect_content_text(texts, json.get("message").and_then(|v| v.get("content")));
    collect_content_text(texts, json.get("item").and_then(|v| v.get("content")));
    collect_content_text(
        texts,
        json.get("item")
            .and_then(|v| v.get("message"))
            .and_then(|v| v.get("content")),
    );
}

fn push_text_path(texts: &mut Vec<String>, json: &serde_json::Value, path: &[&str]) {
    let mut value = json;
    for key in path {
        let Some(next) = value.get(*key) else {
            return;
        };
        value = next;
    }
    if let Some(text) = value.as_str()
        && !text.is_empty()
    {
        texts.push(text.to_string());
    }
}

fn collect_content_text(texts: &mut Vec<String>, value: Option<&serde_json::Value>) {
    match value {
        Some(serde_json::Value::String(text)) if !text.is_empty() => texts.push(text.clone()),
        Some(serde_json::Value::Array(blocks)) => {
            for block in blocks {
                push_text_path(texts, block, &["text"]);
                push_text_path(texts, block, &["content"]);
            }
        }
        _ => {}
    }
}

fn push_text_delta(events: &mut Vec<StreamEvent>, text: Option<&str>) {
    if let Some(text) = text {
        push_non_empty_text(events, text.to_string());
    }
}

fn push_non_empty_text(events: &mut Vec<StreamEvent>, text: String) {
    if !text.trim().is_empty() {
        events.push(StreamEvent::TextDelta { text });
    }
}

fn parse_usage(usage: &serde_json::Value) -> TokenUsage {
    TokenUsage {
        input_tokens: u32_field(usage, &["input_tokens", "prompt_tokens", "input"]),
        output_tokens: u32_field(usage, &["output_tokens", "completion_tokens", "output"]),
        cache_read_tokens: optional_u32_field(
            usage,
            &["cache_read_input_tokens", "cached_input_tokens", "cached"],
        ),
        cache_creation_tokens: optional_u32_field(usage, &["cache_creation_input_tokens"]),
    }
}

fn usage_from_json(json: &serde_json::Value) -> Option<TokenUsage> {
    usage_candidates(json)
        .into_iter()
        .map(parse_usage)
        .find(non_zero_usage)
}

fn usage_candidates(json: &serde_json::Value) -> Vec<&serde_json::Value> {
    let mut values = Vec::new();
    push_value_path(&mut values, json, &["usage"]);
    push_value_path(&mut values, json, &["stats"]);
    push_value_path(&mut values, json, &["payload", "usage"]);
    push_value_path(&mut values, json, &["payload", "info", "last_token_usage"]);
    push_value_path(&mut values, json, &["payload", "info", "total_token_usage"]);
    push_value_path(&mut values, json, &["info", "last_token_usage"]);
    push_value_path(&mut values, json, &["info", "total_token_usage"]);
    values
}

fn push_value_path<'a>(
    values: &mut Vec<&'a serde_json::Value>,
    json: &'a serde_json::Value,
    path: &[&str],
) {
    let mut value = json;
    for key in path {
        let Some(next) = value.get(*key) else {
            return;
        };
        value = next;
    }
    values.push(value);
}

fn non_zero_usage(usage: &TokenUsage) -> bool {
    usage.input_tokens > 0
        || usage.output_tokens > 0
        || usage.cache_read_tokens.unwrap_or(0) > 0
        || usage.cache_creation_tokens.unwrap_or(0) > 0
}

fn u32_field(value: &serde_json::Value, keys: &[&str]) -> u32 {
    optional_u32_field(value, keys).unwrap_or(0)
}

fn optional_u32_field(value: &serde_json::Value, keys: &[&str]) -> Option<u32> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse::<u64>().ok()))
            .map(|v| v.min(u64::from(u32::MAX)) as u32)
    })
}
