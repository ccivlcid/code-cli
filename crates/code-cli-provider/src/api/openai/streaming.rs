//! SSE stream parsing for OpenAI Chat Completions. Translates the wire-format
//! `data: { ... }` lines into code-cli's `StreamEvent`s, including incremental
//! tool-call assembly across multiple delta chunks.

use crate::traits::StreamResult;
use crate::types::{ProviderError, RateLimitSnapshot, StopReason, StreamEvent, TokenUsage};
use futures::Stream;
use std::collections::HashMap;
use std::pin::Pin;

/// Build the SSE-decoding stream from an HTTP response. Taking the
/// [`reqwest::Response`] (rather than a generic byte stream) keeps the
/// `bytes`/`reqwest` types out of this module's public signature so the
/// caller in `openai.rs` does not need to thread crate-internal types.
pub(super) fn build_stream(
    response: reqwest::Response,
    rate_limits: Option<RateLimitSnapshot>,
) -> StreamResult {
    let byte_stream = response.bytes_stream();
    let stream: Pin<Box<dyn Stream<Item = Result<StreamEvent, ProviderError>> + Send>> =
        Box::pin(async_stream::stream! {
            use futures::StreamExt;

            if let Some(rate_limits) = rate_limits {
                yield Ok(StreamEvent::RateLimits(rate_limits));
            }

            let mut buffer = String::new();
            // index -> (id, name, arguments_buffer) accumulated across deltas
            let mut tool_calls: HashMap<u32, (String, String, String)> = HashMap::new();

            futures::pin_mut!(byte_stream);

            while let Some(chunk_result) = byte_stream.next().await {
                let chunk = match chunk_result {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        yield Err(ProviderError::Network(e));
                        break;
                    }
                };

                buffer.push_str(&String::from_utf8_lossy(&chunk));

                while let Some(pos) = buffer.find("\n\n") {
                    let event_block = buffer[..pos].to_string();
                    buffer = buffer[pos + 2..].to_string();

                    for line in event_block.lines() {
                        let line = line.trim();
                        if !line.starts_with("data: ") {
                            continue;
                        }
                        let data = &line[6..];

                        if data == "[DONE]" {
                            continue;
                        }

                        for event in events_from_sse_data(data, &mut tool_calls) {
                            yield Ok(event);
                        }
                    }
                }
            }
        });
    stream
}

fn events_from_sse_data(
    data: &str,
    tool_calls: &mut HashMap<u32, (String, String, String)>,
) -> Vec<StreamEvent> {
    if data == "[DONE]" {
        return Vec::new();
    }
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(data) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    if let Some(usage) = parsed.get("usage") {
        events.push(StreamEvent::Usage(parse_usage(usage)));
    }
    let Some(choices) = parsed.get("choices").and_then(|c| c.as_array()) else {
        return events;
    };
    for choice in choices {
        push_choice_events(choice, tool_calls, &mut events);
    }
    events
}

fn push_choice_events(
    choice: &serde_json::Value,
    tool_calls: &mut HashMap<u32, (String, String, String)>,
    events: &mut Vec<StreamEvent>,
) {
    if let Some(delta) = choice.get("delta") {
        push_delta_events(delta, tool_calls, events);
    }
    if let Some(reason) = choice.get("finish_reason").and_then(|r| r.as_str()) {
        push_finish_events(reason, tool_calls, events);
    }
}

fn push_delta_events(
    delta: &serde_json::Value,
    tool_calls: &mut HashMap<u32, (String, String, String)>,
    events: &mut Vec<StreamEvent>,
) {
    if let Some(content) = delta
        .get("content")
        .and_then(|c| c.as_str())
        .filter(|c| !c.is_empty())
    {
        events.push(StreamEvent::TextDelta {
            text: content.to_string(),
        });
    }
    let Some(tc_array) = delta.get("tool_calls").and_then(|t| t.as_array()) else {
        return;
    };
    for tc in tc_array {
        push_tool_delta(tc, tool_calls, events);
    }
}

fn push_tool_delta(
    tc: &serde_json::Value,
    tool_calls: &mut HashMap<u32, (String, String, String)>,
    events: &mut Vec<StreamEvent>,
) {
    let idx = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as u32;
    if let Some(id) = tc.get("id").and_then(|i| i.as_str()) {
        let name = tc
            .get("function")
            .and_then(|f| f.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .to_string();
        tool_calls.insert(idx, (id.to_string(), name.clone(), String::new()));
        events.push(StreamEvent::ToolUseStart {
            id: id.to_string(),
            name,
        });
    }
    if let Some((args, entry)) = tc
        .get("function")
        .and_then(|f| f.get("arguments"))
        .and_then(|a| a.as_str())
        .and_then(|args| tool_calls.get_mut(&idx).map(|entry| (args, entry)))
    {
        entry.2.push_str(args);
        events.push(StreamEvent::ToolUseInputDelta {
            id: entry.0.clone(),
            delta: args.to_string(),
        });
    }
}

fn push_finish_events(
    reason: &str,
    tool_calls: &mut HashMap<u32, (String, String, String)>,
    events: &mut Vec<StreamEvent>,
) {
    for (_, (id, name, args)) in tool_calls.drain() {
        let input = serde_json::from_str(&args).unwrap_or(serde_json::json!({}));
        events.push(StreamEvent::ToolUseComplete { id, name, input });
    }
    let stop_reason = match reason {
        "stop" => StopReason::EndTurn,
        "tool_calls" => StopReason::ToolUse,
        "length" => StopReason::MaxTokens,
        _ => StopReason::EndTurn,
    };
    events.push(StreamEvent::MessageStop { stop_reason });
}

fn parse_usage(usage: &serde_json::Value) -> TokenUsage {
    let input_tokens = usage
        .get("prompt_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let output_tokens = usage
        .get("completion_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    TokenUsage {
        input_tokens,
        output_tokens,
        cache_read_tokens: None,
        cache_creation_tokens: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(
        data: &str,
        tool_calls: &mut HashMap<u32, (String, String, String)>,
    ) -> Vec<StreamEvent> {
        events_from_sse_data(data, tool_calls)
    }

    #[test]
    fn openai_compatible_sse_smoke_parses_text_usage_and_stop() {
        let mut tool_calls = HashMap::new();
        let mut events = collect(
            r#"{"choices":[{"delta":{"content":"hi"},"finish_reason":null}],"usage":{"prompt_tokens":7,"completion_tokens":2}}"#,
            &mut tool_calls,
        );
        events.extend(collect(
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            &mut tool_calls,
        ));

        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::TextDelta { text } if text == "hi"
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::Usage(usage)
                if usage.input_tokens == 7 && usage.output_tokens == 2
        )));
        assert!(matches!(
            events.last(),
            Some(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn
            })
        ));
    }

    #[test]
    fn openai_compatible_sse_smoke_assembles_tool_call_across_chunks() {
        let mut tool_calls = HashMap::new();
        let mut events = collect(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"Read","arguments":"{\"path\""}}]},"finish_reason":null}]}"#,
            &mut tool_calls,
        );
        events.extend(collect(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":":\"Cargo.toml\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            &mut tool_calls,
        ));

        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::ToolUseStart { id, name } if id == "call_1" && name == "Read"
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::ToolUseComplete { id, name, input }
                if id == "call_1" && name == "Read" && input["path"] == "Cargo.toml"
        )));
        assert!(matches!(
            events.last(),
            Some(StreamEvent::MessageStop {
                stop_reason: StopReason::ToolUse
            })
        ));
    }

    #[test]
    fn openai_compatible_sse_smoke_ignores_malformed_json_line() {
        let mut tool_calls = HashMap::new();

        let events = collect("{not json", &mut tool_calls);

        assert!(events.is_empty());
        assert!(tool_calls.is_empty());
    }
}
