use async_trait::async_trait;
use futures::stream::StreamExt;

use crate::streaming::{SseEvent, ToolBlockTracker, parse_sse_event};
use crate::traits::{LlmProvider, StreamResult};
use crate::types::{
    ApiMessage, CompletionRequest, ProviderCapabilities, ProviderError, StreamEvent,
    is_prompt_too_long_error,
};

mod models;

/// Anthropic API 프로바이더
pub struct AnthropicProvider {
    client: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl AnthropicProvider {
    pub fn new(api_key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
            base_url: "https://api.anthropic.com".to_string(),
        }
    }

    pub fn with_base_url(mut self, base_url: String) -> Self {
        self.base_url = base_url;
        self
    }

    fn build_request_body(&self, request: &CompletionRequest) -> serde_json::Value {
        let messages_json = serialize_messages_with_cache_breakpoint(&request.messages);
        let mut body = serde_json::json!({
            "model": request.model,
            "max_tokens": request.max_tokens,
            "stream": true,
            "messages": messages_json,
        });

        // The system prompt, tool schema, and prior conversation are the
        // most stable, longest parts of every turn — prompt-cache
        // breakpoints there cut input cost by ~90% and improve latency
        // substantially on long coding sessions. Anthropic allows up to 4
        // breakpoints; we use up to 3: system, last tool, and the last
        // block of the message just before the current user turn.
        if !request.system_prompt.is_empty() {
            body["system"] = serde_json::json!([
                {
                    "type": "text",
                    "text": request.system_prompt,
                    "cache_control": { "type": "ephemeral" },
                }
            ]);
        }

        if !request.tools.is_empty() {
            let mut tools_json = serde_json::to_value(&request.tools).unwrap_or_default();
            if let Some(array) = tools_json.as_array_mut()
                && let Some(last) = array.last_mut()
                && let Some(map) = last.as_object_mut()
            {
                map.insert(
                    "cache_control".to_string(),
                    serde_json::json!({ "type": "ephemeral" }),
                );
            }
            body["tools"] = tools_json;
        }

        if let Some(temp) = request.temperature {
            body["temperature"] = serde_json::json!(temp);
        }

        body
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let body = self.build_request_body(&request);
        let url = format!("{}/v1/messages", self.base_url);

        let response = self
            .client
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .json(&body)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            if status.as_u16() == 429 {
                let retry_after_ms = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(|secs| secs * 1000)
                    .unwrap_or(60_000);
                return Err(ProviderError::RateLimit { retry_after_ms });
            }
            let error_text = response.text().await.unwrap_or_default();
            if status.as_u16() == 401 {
                return Err(ProviderError::Authentication(error_text));
            }
            if is_prompt_too_long_error(status.as_u16(), &error_text) {
                return Err(ProviderError::PromptTooLong);
            }
            return Err(ProviderError::Api {
                status: status.as_u16(),
                message: error_text,
            });
        }

        let rate_limits = crate::rate_limit::anthropic_headers("anthropic", response.headers());
        let byte_stream = response.bytes_stream();

        // SSE 파싱을 위한 상태
        let stream = async_stream::stream! {
            if let Some(rate_limits) = rate_limits {
                yield Ok(StreamEvent::RateLimits(rate_limits));
            }

            let mut tool_blocks = ToolBlockTracker::default();
            let mut buffer = String::with_capacity(8192);

            let mut byte_stream = std::pin::pin!(byte_stream);

            while let Some(chunk_result) = byte_stream.next().await {
                match chunk_result {
                    Ok(bytes) => {
                        // Avoid double allocation: append directly
                        match std::str::from_utf8(&bytes) {
                            Ok(s) => buffer.push_str(s),
                            Err(_) => buffer.push_str(&String::from_utf8_lossy(&bytes)),
                        }
                    }
                    Err(e) => {
                        yield Err(ProviderError::Network(e));
                        break;
                    }
                };

                // SSE 이벤트 파싱: "data: {...}\n\n" 형식
                // Process all complete events in the buffer without re-allocating
                while let Some(pos) = buffer.find("\n\n") {
                    let event_end = pos + 2;

                    // Parse within the existing buffer slice
                    for line in buffer[..pos].lines() {
                        if let Some(data) = line.strip_prefix("data: ") {
                            if data == "[DONE]" {
                                break;
                            }
                            match serde_json::from_str::<SseEvent>(data) {
                                Ok(sse_event) => {
                                    let events = parse_sse_event(
                                        &sse_event,
                                        &mut tool_blocks,
                                    );
                                    for event in events {
                                        yield event;
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!("SSE parse error: {} - data: {}", e, data);
                                }
                            }
                        }
                    }

                    // Shift remaining data to front without new allocation
                    buffer.drain(..event_end);
                }
            }
        };

        Ok(Box::pin(stream))
    }

    fn context_window(&self, model: &str) -> u32 {
        match model {
            m if m.contains("opus-4-7") => 1_000_000,
            m if m.contains("opus") => 200_000,
            m if m.contains("sonnet") => 200_000,
            m if m.contains("haiku") => 200_000,
            _ => 200_000,
        }
    }

    fn max_output_tokens(&self, model: &str) -> u32 {
        match model {
            m if m.contains("opus-4-7") => 64_000,
            m if m.contains("opus-4-6") => 64_000,
            m if m.contains("opus-4-1") => 32_000,
            m if m.contains("opus-4") => 32_000,
            m if m.contains("haiku-4-5") => 32_000,
            m if m.contains("sonnet-4") => 64_000,
            m if m.contains("3-7-sonnet") => 64_000,
            m if m.contains("opus") => 32_000,
            m if m.contains("sonnet") => 32_000,
            m if m.contains("haiku") => 8_192,
            _ => 32_000,
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::native_api("anthropic")
    }

    async fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        models::fetch_model_ids(&self.client, &self.base_url, &self.api_key).await
    }
}

/// Serialize messages and attach an ephemeral cache breakpoint to the last
/// block of the second-to-last message.
///
/// The latest user message changes every turn so caching it is wasted; the
/// message before it is typically the previous assistant response, which is
/// stable and benefits from cache reuse. Falls back gracefully when the
/// conversation has fewer than two messages or content shapes that don't
/// accept cache_control.
fn serialize_messages_with_cache_breakpoint(messages: &[ApiMessage]) -> serde_json::Value {
    let mut value = serde_json::to_value(messages).unwrap_or_default();
    if messages.len() < 2 {
        return value;
    }
    let break_idx = messages.len() - 2;
    let Some(arr) = value.as_array_mut() else {
        return value;
    };
    let Some(message) = arr.get_mut(break_idx) else {
        return value;
    };
    let Some(content) = message.get_mut("content") else {
        return value;
    };
    let Some(blocks) = content.as_array_mut() else {
        return value;
    };
    let Some(last_block) = blocks.last_mut() else {
        return value;
    };
    let Some(last_block_map) = last_block.as_object_mut() else {
        return value;
    };
    last_block_map.insert(
        "cache_control".to_string(),
        serde_json::json!({ "type": "ephemeral" }),
    );
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ApiMessage, ContentBlock, Role};

    fn text_msg(role: Role, text: impl Into<String>) -> ApiMessage {
        ApiMessage {
            role,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }

    #[test]
    fn request_body_preserves_more_than_eight_messages() {
        let provider = AnthropicProvider::new("test-key".to_string());
        let mut messages = Vec::new();
        for idx in 0..12 {
            let role = if idx % 2 == 0 {
                Role::User
            } else {
                Role::Assistant
            };
            messages.push(text_msg(role, format!("api-context-marker-{idx:02}")));
        }
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages,
            system_prompt: "system context".to_string(),
            tools: vec![],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        let sent = body["messages"].as_array().expect("messages array");

        assert_eq!(sent.len(), 12);
        assert_eq!(sent[0]["content"][0]["text"], "api-context-marker-00");
        assert_eq!(sent[11]["content"][0]["text"], "api-context-marker-11");
        // System is now sent in the array-of-content form so we can attach
        // a cache breakpoint to it.
        let system = body["system"].as_array().expect("system array");
        assert_eq!(system.len(), 1);
        assert_eq!(system[0]["type"], "text");
        assert_eq!(system[0]["text"], "system context");
        assert_eq!(system[0]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn request_body_caches_last_tool_definition() {
        use crate::types::ToolDefinition;
        let provider = AnthropicProvider::new("test-key".to_string());
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages: vec![text_msg(Role::User, "hi")],
            system_prompt: "sys".to_string(),
            tools: vec![
                ToolDefinition {
                    name: "Read".to_string(),
                    description: "read".to_string(),
                    input_schema: serde_json::json!({"type":"object"}),
                },
                ToolDefinition {
                    name: "Bash".to_string(),
                    description: "bash".to_string(),
                    input_schema: serde_json::json!({"type":"object"}),
                },
            ],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        let tools = body["tools"].as_array().expect("tools array");

        assert_eq!(tools.len(), 2);
        // Only the last tool carries the breakpoint — Anthropic caches
        // everything up to and including the marked block.
        assert!(tools[0].get("cache_control").is_none());
        assert_eq!(tools[1]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn request_body_omits_system_array_when_prompt_empty() {
        let provider = AnthropicProvider::new("test-key".to_string());
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages: vec![text_msg(Role::User, "hi")],
            system_prompt: String::new(),
            tools: vec![],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        assert!(body.get("system").is_none());
    }

    #[test]
    fn request_body_caches_message_before_latest_user_turn() {
        let provider = AnthropicProvider::new("test-key".to_string());
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages: vec![
                text_msg(Role::User, "first question"),
                text_msg(Role::Assistant, "first answer (stable history)"),
                text_msg(Role::User, "follow-up question"),
            ],
            system_prompt: String::new(),
            tools: vec![],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        let messages = body["messages"].as_array().expect("messages array");

        // Cache breakpoint sits on the last block of the second-to-last
        // message — the assistant's previous reply — so the entire prefix
        // up to and including that turn becomes cacheable.
        assert!(messages[0]["content"][0].get("cache_control").is_none());
        assert_eq!(
            messages[1]["content"][0]["cache_control"]["type"],
            "ephemeral"
        );
        assert!(messages[2]["content"][0].get("cache_control").is_none());
    }

    #[test]
    fn request_body_omits_message_cache_breakpoint_for_single_turn() {
        let provider = AnthropicProvider::new("test-key".to_string());
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages: vec![text_msg(Role::User, "only message")],
            system_prompt: String::new(),
            tools: vec![],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        let messages = body["messages"].as_array().expect("messages array");

        assert_eq!(messages.len(), 1);
        assert!(messages[0]["content"][0].get("cache_control").is_none());
    }

    #[test]
    fn request_body_preserves_long_message_content() {
        let provider = AnthropicProvider::new("test-key".to_string());
        let long = format!("{} api-long-context-tail", "x".repeat(8_000));
        let request = CompletionRequest {
            model: "claude-sonnet-4-6".to_string(),
            messages: vec![text_msg(Role::User, long)],
            system_prompt: String::new(),
            tools: vec![],
            max_tokens: 1024,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };

        let body = provider.build_request_body(&request);
        let text = body["messages"][0]["content"][0]["text"]
            .as_str()
            .expect("text");

        assert!(text.contains("api-long-context-tail"));
        assert!(text.len() > 8_000);
    }
}
