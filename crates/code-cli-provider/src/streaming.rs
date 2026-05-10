use std::collections::HashMap;

use crate::types::{ProviderError, StopReason, StreamEvent, TokenUsage};
use serde::Deserialize;

/// Anthropic SSE 이벤트 파서
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
pub enum SseEvent {
    #[serde(rename = "message_start")]
    MessageStart { message: MessagePayload },
    #[serde(rename = "content_block_start")]
    ContentBlockStart {
        index: usize,
        content_block: ContentBlockPayload,
    },
    #[serde(rename = "content_block_delta")]
    ContentBlockDelta { index: usize, delta: DeltaPayload },
    #[serde(rename = "content_block_stop")]
    ContentBlockStop { index: usize },
    #[serde(rename = "message_delta")]
    MessageDelta {
        delta: MessageDeltaPayload,
        usage: Option<UsagePayload>,
    },
    #[serde(rename = "message_stop")]
    MessageStop,
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "error")]
    Error { error: ErrorPayload },
}

#[derive(Debug, Deserialize)]
pub struct MessagePayload {
    pub id: Option<String>,
    pub usage: Option<UsagePayload>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
pub enum ContentBlockPayload {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse { id: String, name: String },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
pub enum DeltaPayload {
    #[serde(rename = "text_delta")]
    TextDelta { text: String },
    #[serde(rename = "input_json_delta")]
    InputJsonDelta { partial_json: String },
    #[serde(rename = "thinking_delta")]
    ThinkingDelta { thinking: String },
}

#[derive(Debug, Deserialize)]
pub struct MessageDeltaPayload {
    pub stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UsagePayload {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub cache_creation_input_tokens: Option<u32>,
    pub cache_read_input_tokens: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ErrorPayload {
    pub message: String,
}

/// SSE 이벤트를 StreamEvent로 변환
#[derive(Default)]
pub struct ToolBlockTracker {
    active: HashMap<usize, ToolBlockState>,
}

struct ToolBlockState {
    id: String,
    name: String,
    input_buf: String,
}

pub fn parse_sse_event(
    event: &SseEvent,
    tool_blocks: &mut ToolBlockTracker,
) -> Vec<Result<StreamEvent, ProviderError>> {
    let mut results = Vec::new();

    match event {
        SseEvent::MessageStart { message } => {
            if let Some(usage) = &message.usage {
                results.push(Ok(StreamEvent::Usage(TokenUsage {
                    input_tokens: usage.input_tokens.unwrap_or(0),
                    output_tokens: usage.output_tokens.unwrap_or(0),
                    cache_read_tokens: usage.cache_read_input_tokens,
                    cache_creation_tokens: usage.cache_creation_input_tokens,
                })));
            }
        }
        SseEvent::ContentBlockStart {
            index,
            content_block,
        } => match content_block {
            ContentBlockPayload::Text { .. } => {}
            ContentBlockPayload::ToolUse { id, name } => {
                tool_blocks.active.insert(
                    *index,
                    ToolBlockState {
                        id: id.clone(),
                        name: name.clone(),
                        input_buf: String::new(),
                    },
                );
                results.push(Ok(StreamEvent::ToolUseStart {
                    id: id.clone(),
                    name: name.clone(),
                }));
            }
        },
        SseEvent::ContentBlockDelta { index, delta } => match delta {
            DeltaPayload::TextDelta { text } => {
                results.push(Ok(StreamEvent::TextDelta { text: text.clone() }));
            }
            DeltaPayload::InputJsonDelta { partial_json } => {
                if let Some(tool) = tool_blocks.active.get_mut(index) {
                    tool.input_buf.push_str(partial_json);
                    results.push(Ok(StreamEvent::ToolUseInputDelta {
                        id: tool.id.clone(),
                        delta: partial_json.clone(),
                    }));
                }
            }
            DeltaPayload::ThinkingDelta { thinking } => {
                results.push(Ok(StreamEvent::ThinkingDelta {
                    text: thinking.clone(),
                }));
            }
        },
        SseEvent::ContentBlockStop { index } => {
            if let Some(tool) = tool_blocks.active.remove(index) {
                let input = serde_json::from_str(&tool.input_buf)
                    .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                results.push(Ok(StreamEvent::ToolUseComplete {
                    id: tool.id,
                    name: tool.name,
                    input,
                }));
            }
        }
        SseEvent::MessageDelta { delta, usage } => {
            if let Some(usage) = usage {
                results.push(Ok(StreamEvent::Usage(TokenUsage {
                    input_tokens: usage.input_tokens.unwrap_or(0),
                    output_tokens: usage.output_tokens.unwrap_or(0),
                    cache_read_tokens: usage.cache_read_input_tokens,
                    cache_creation_tokens: usage.cache_creation_input_tokens,
                })));
            }
            if let Some(reason) = &delta.stop_reason {
                let stop_reason = match reason.as_str() {
                    "end_turn" => StopReason::EndTurn,
                    "tool_use" => StopReason::ToolUse,
                    "max_tokens" => StopReason::MaxTokens,
                    "stop_sequence" => StopReason::StopSequence,
                    _ => StopReason::EndTurn,
                };
                results.push(Ok(StreamEvent::MessageStop { stop_reason }));
            }
        }
        SseEvent::MessageStop => {}
        SseEvent::Ping => {}
        SseEvent::Error { error } => {
            results.push(Ok(StreamEvent::Error(error.message.clone())));
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_events(event: &SseEvent, tracker: &mut ToolBlockTracker) -> Vec<StreamEvent> {
        parse_sse_event(event, tracker)
            .into_iter()
            .map(|event| event.expect("SSE parser should not emit provider errors"))
            .collect()
    }

    #[test]
    fn message_start_forwards_cache_tokens_to_token_usage() {
        let mut tracker = ToolBlockTracker::default();
        let event = SseEvent::MessageStart {
            message: MessagePayload {
                id: Some("msg_1".to_string()),
                usage: Some(UsagePayload {
                    input_tokens: Some(1_500),
                    output_tokens: Some(0),
                    cache_creation_input_tokens: Some(800),
                    cache_read_input_tokens: Some(700),
                }),
            },
        };

        let events = ok_events(&event, &mut tracker);

        assert_eq!(events.len(), 1);
        let StreamEvent::Usage(usage) = &events[0] else {
            panic!("expected usage event, got {:?}", events[0]);
        };
        assert_eq!(usage.cache_read_tokens, Some(700));
        assert_eq!(usage.cache_creation_tokens, Some(800));
    }

    #[test]
    fn tool_input_is_tracked_by_content_block_index() {
        let mut tracker = ToolBlockTracker::default();

        let read_start = SseEvent::ContentBlockStart {
            index: 0,
            content_block: ContentBlockPayload::ToolUse {
                id: "toolu_read".to_string(),
                name: "Read".to_string(),
            },
        };
        let bash_start = SseEvent::ContentBlockStart {
            index: 1,
            content_block: ContentBlockPayload::ToolUse {
                id: "toolu_bash".to_string(),
                name: "Bash".to_string(),
            },
        };

        let _ = ok_events(&read_start, &mut tracker);
        let _ = ok_events(&bash_start, &mut tracker);
        let _ = ok_events(
            &SseEvent::ContentBlockDelta {
                index: 1,
                delta: DeltaPayload::InputJsonDelta {
                    partial_json: "{\"command\":\"cargo check\"}".to_string(),
                },
            },
            &mut tracker,
        );
        let _ = ok_events(
            &SseEvent::ContentBlockDelta {
                index: 0,
                delta: DeltaPayload::InputJsonDelta {
                    partial_json: "{\"file_path\":\"WORKLOG.md\"}".to_string(),
                },
            },
            &mut tracker,
        );

        let read_events = ok_events(&SseEvent::ContentBlockStop { index: 0 }, &mut tracker);
        let bash_events = ok_events(&SseEvent::ContentBlockStop { index: 1 }, &mut tracker);

        assert!(matches!(
            read_events.as_slice(),
            [StreamEvent::ToolUseComplete { id, name, input }]
                if id == "toolu_read"
                    && name == "Read"
                    && input.get("file_path").and_then(|value| value.as_str())
                        == Some("WORKLOG.md")
        ));
        assert!(matches!(
            bash_events.as_slice(),
            [StreamEvent::ToolUseComplete { id, name, input }]
                if id == "toolu_bash"
                    && name == "Bash"
                    && input.get("command").and_then(|value| value.as_str())
                        == Some("cargo check")
        ));
    }
}
