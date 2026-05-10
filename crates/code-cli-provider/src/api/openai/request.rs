//! OpenAI Chat Completions request body construction. Translates code-cli's
//! internal `CompletionRequest` (Anthropic-shaped) into the OpenAI wire
//! format, including tool calls, tool results, and multimodal images.

use std::hash::{Hash, Hasher};

use super::MaxTokensField;
use crate::types::{ApiMessage, CompletionRequest, ContentBlock, Role, ToolDefinition};

pub(super) fn build_request_body(
    request: &CompletionRequest,
    max_tokens_field: MaxTokensField,
    send_prompt_cache_key: bool,
) -> serde_json::Value {
    let mut body = serde_json::json!({
        "model": request.model,
        "messages": build_messages(&request.system_prompt, &request.messages),
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    body[max_tokens_field.wire_name()] = serde_json::json!(request.max_tokens);

    if let Some(temp) = request.temperature {
        body["temperature"] = serde_json::json!(temp);
    }

    let tools = build_tools(&request.tools);
    if !tools.is_empty() {
        body["tools"] = serde_json::json!(tools);
    }

    // OpenAI's chat-completions cache router uses `prompt_cache_key` as a
    // session-grouping hint. We only send it to providers that actually
    // honor it: Google's OpenAI-compat gateway and many third-party
    // OpenAI-compatible servers either reject unknown fields or have their
    // own caching mechanism (Gemini uses `cachedContents`). Empty system
    // prompts skip the field; OpenAI already auto-caches identical
    // prefixes without it.
    if send_prompt_cache_key
        && let Some(key) = derive_prompt_cache_key(&request.system_prompt, &request.tools)
    {
        body["prompt_cache_key"] = serde_json::json!(key);
    }

    body
}

fn derive_prompt_cache_key(system_prompt: &str, tools: &[ToolDefinition]) -> Option<String> {
    if system_prompt.is_empty() && tools.is_empty() {
        return None;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    system_prompt.hash(&mut hasher);
    for tool in tools {
        tool.name.hash(&mut hasher);
    }
    Some(format!("code-cli-{:016x}", hasher.finish()))
}

pub(super) fn build_messages(
    system_prompt: &str,
    messages: &[ApiMessage],
) -> Vec<serde_json::Value> {
    let mut out = Vec::new();

    if !system_prompt.is_empty() {
        out.push(serde_json::json!({
            "role": "system",
            "content": system_prompt,
        }));
    }

    for msg in messages {
        let role = openai_role(&msg.role);
        let has_tool_results = msg
            .content
            .iter()
            .any(|b| matches!(b, ContentBlock::ToolResult { .. }));
        let has_tool_use = msg
            .content
            .iter()
            .any(|b| matches!(b, ContentBlock::ToolUse { .. }));

        if has_tool_results {
            push_tool_result_messages(&msg.content, &mut out);
        } else if has_tool_use {
            out.push(build_assistant_with_tool_calls(&msg.content));
        } else {
            push_plain_or_multimodal(role, &msg.content, &mut out);
        }
    }

    out
}

fn build_tools(tools: &[ToolDefinition]) -> Vec<serde_json::Value> {
    tools
        .iter()
        .map(|t| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.input_schema,
                }
            })
        })
        .collect()
}

fn openai_role(role: &Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

fn push_tool_result_messages(blocks: &[ContentBlock], out: &mut Vec<serde_json::Value>) {
    for block in blocks {
        match block {
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                ..
            } => {
                out.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": tool_use_id,
                    "content": content,
                }));
            }
            ContentBlock::Text { text } => {
                out.push(serde_json::json!({
                    "role": "user",
                    "content": text,
                }));
            }
            _ => {}
        }
    }
}

fn build_assistant_with_tool_calls(blocks: &[ContentBlock]) -> serde_json::Value {
    let mut text_parts = String::new();
    let mut tool_calls = Vec::new();

    for block in blocks {
        match block {
            ContentBlock::Text { text } => text_parts.push_str(text),
            ContentBlock::ToolUse { id, name, input } => {
                tool_calls.push(serde_json::json!({
                    "id": id,
                    "type": "function",
                    "function": {
                        "name": name,
                        "arguments": input.to_string(),
                    }
                }));
            }
            _ => {}
        }
    }

    let mut msg_obj = serde_json::json!({ "role": "assistant" });
    if !text_parts.is_empty() {
        msg_obj["content"] = serde_json::json!(text_parts);
    } else {
        msg_obj["content"] = serde_json::Value::Null;
    }
    if !tool_calls.is_empty() {
        msg_obj["tool_calls"] = serde_json::json!(tool_calls);
    }
    msg_obj
}

fn push_plain_or_multimodal(
    role: &'static str,
    blocks: &[ContentBlock],
    out: &mut Vec<serde_json::Value>,
) {
    let has_image = blocks
        .iter()
        .any(|b| matches!(b, ContentBlock::Image { .. }));

    if has_image {
        let parts = build_multimodal_parts(blocks);
        out.push(serde_json::json!({ "role": role, "content": parts }));
    } else {
        let text: String = blocks
            .iter()
            .filter_map(|b| {
                if let ContentBlock::Text { text } = b {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        out.push(serde_json::json!({ "role": role, "content": text }));
    }
}

fn build_multimodal_parts(blocks: &[ContentBlock]) -> Vec<serde_json::Value> {
    let mut parts = Vec::new();
    for block in blocks {
        match block {
            ContentBlock::Text { text } => {
                parts.push(serde_json::json!({ "type": "text", "text": text }));
            }
            ContentBlock::Image { source } => {
                let url = format!("data:{};base64,{}", source.media_type, source.data);
                parts.push(serde_json::json!({
                    "type": "image_url",
                    "image_url": { "url": url },
                }));
            }
            _ => {}
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{build_messages, build_request_body};
    use crate::api::openai::MaxTokensField;
    use crate::types::{ApiMessage, ContentBlock, Role};

    fn request_with_max_tokens(max_tokens: u32) -> crate::types::CompletionRequest {
        crate::types::CompletionRequest {
            model: "test-model".to_string(),
            messages: vec![ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "hello".to_string(),
                }],
            }],
            system_prompt: String::new(),
            tools: vec![],
            max_tokens,
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        }
    }

    #[test]
    fn request_body_can_use_legacy_max_tokens_field() {
        let body = build_request_body(
            &request_with_max_tokens(123),
            MaxTokensField::MaxTokens,
            false,
        );

        assert_eq!(body["max_tokens"], 123);
        assert!(body.get("max_completion_tokens").is_none());
    }

    #[test]
    fn request_body_defaults_to_max_completion_tokens_field() {
        let body = build_request_body(
            &request_with_max_tokens(456),
            MaxTokensField::MaxCompletionTokens,
            false,
        );

        assert_eq!(body["max_completion_tokens"], 456);
        assert!(body.get("max_tokens").is_none());
    }

    #[test]
    fn image_block_serializes_as_image_url_data_url() {
        let msg = ApiMessage {
            role: Role::User,
            content: vec![
                ContentBlock::image_base64("image/png", "AAAA"),
                ContentBlock::Text {
                    text: "describe".into(),
                },
            ],
        };
        let built = build_messages("", &[msg]);
        assert_eq!(built.len(), 1);
        let parts = built[0]
            .get("content")
            .and_then(|c| c.as_array())
            .expect("content array");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], "image_url");
        assert_eq!(parts[0]["image_url"]["url"], "data:image/png;base64,AAAA");
        assert_eq!(parts[1]["type"], "text");
        assert_eq!(parts[1]["text"], "describe");
    }

    #[test]
    fn build_messages_preserves_more_than_eight_messages() {
        let messages = (0..12)
            .map(|idx| ApiMessage {
                role: if idx % 2 == 0 {
                    Role::User
                } else {
                    Role::Assistant
                },
                content: vec![ContentBlock::Text {
                    text: format!("api-context-marker-{idx:02}"),
                }],
            })
            .collect::<Vec<_>>();

        let built = build_messages("system context", &messages);

        assert_eq!(built.len(), 13);
        assert_eq!(built[0]["role"], "system");
        assert_eq!(built[1]["content"], "api-context-marker-00");
        assert_eq!(built[12]["content"], "api-context-marker-11");
    }

    #[test]
    fn prompt_cache_key_is_stable_for_same_prefix() {
        let mut req = request_with_max_tokens(64);
        req.system_prompt = "code-cli session prompt".to_string();
        req.messages.push(crate::types::ApiMessage {
            role: crate::types::Role::User,
            content: vec![crate::types::ContentBlock::Text {
                text: "another turn".to_string(),
            }],
        });

        let body_a = build_request_body(&req, MaxTokensField::MaxCompletionTokens, true);
        // Mutate only the latest user message, keeping system prompt intact.
        // The cache key must stay stable so OpenAI's router keeps routing
        // both turns into the same cache shard.
        req.messages[0] = crate::types::ApiMessage {
            role: crate::types::Role::User,
            content: vec![crate::types::ContentBlock::Text {
                text: "different question".to_string(),
            }],
        };
        let body_b = build_request_body(&req, MaxTokensField::MaxCompletionTokens, true);

        assert!(body_a["prompt_cache_key"].is_string());
        assert_eq!(body_a["prompt_cache_key"], body_b["prompt_cache_key"]);
    }

    #[test]
    fn prompt_cache_key_rotates_when_system_prompt_changes() {
        let mut req = request_with_max_tokens(64);
        req.system_prompt = "code-cli session prompt v1".to_string();
        let body_a = build_request_body(&req, MaxTokensField::MaxCompletionTokens, true);

        req.system_prompt = "code-cli session prompt v2 (skill activated)".to_string();
        let body_b = build_request_body(&req, MaxTokensField::MaxCompletionTokens, true);

        assert_ne!(body_a["prompt_cache_key"], body_b["prompt_cache_key"]);
    }

    #[test]
    fn prompt_cache_key_omitted_when_no_stable_prefix() {
        let req = request_with_max_tokens(64);
        // Default request has empty system prompt and no tools, so there is
        // no stable prefix to group on. OpenAI's auto-prefix caching still
        // fires; we just don't lie about a grouping that doesn't exist.
        let body = build_request_body(&req, MaxTokensField::MaxCompletionTokens, true);

        assert!(body.get("prompt_cache_key").is_none());
    }

    #[test]
    fn prompt_cache_key_suppressed_for_non_openai_compatible_routers() {
        let mut req = request_with_max_tokens(64);
        req.system_prompt = "code-cli session prompt".to_string();
        // Gemini OpenAI-compat and custom servers receive `false` from the
        // OpenAiProvider call site so unknown-field rejection (e.g. Google's
        // generativelanguage.googleapis.com/openai gateway) cannot break a
        // request that would otherwise have succeeded.
        let body = build_request_body(&req, MaxTokensField::MaxCompletionTokens, false);

        assert!(body.get("prompt_cache_key").is_none());
    }

    #[test]
    fn build_messages_preserves_long_message_content() {
        let long = format!("{} api-long-context-tail", "x".repeat(8_000));
        let msg = ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text { text: long }],
        };

        let built = build_messages("", &[msg]);
        let text = built[0]["content"].as_str().expect("text");

        assert!(text.contains("api-long-context-tail"));
        assert!(text.len() > 8_000);
    }
}
