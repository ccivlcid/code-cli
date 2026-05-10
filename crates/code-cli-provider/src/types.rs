use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityLevel {
    Full,
    Partial,
    Unavailable,
}

impl CapabilityLevel {
    pub fn label(self) -> &'static str {
        match self {
            CapabilityLevel::Full => "full",
            CapabilityLevel::Partial => "partial",
            CapabilityLevel::Unavailable => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderRuntime {
    NativeApi,
    CustomApi,
    WrapCli,
}

impl ProviderRuntime {
    pub fn badge(self) -> &'static str {
        match self {
            ProviderRuntime::NativeApi => "NATIVE",
            ProviderRuntime::CustomApi => "CUSTOM",
            ProviderRuntime::WrapCli => "WRAP",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ProviderRuntime::NativeApi => "code-cli owns native tools, permissions, hooks, and MCP",
            ProviderRuntime::CustomApi => {
                "code-cli-native runtime for local/private OpenAI-compatible APIs"
            }
            ProviderRuntime::WrapCli => "External CLI owns its internal tool loop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub runtime: ProviderRuntime,
    pub native_tool_calling: CapabilityLevel,
    pub code_cli_permissions: CapabilityLevel,
    pub code_cli_hooks: CapabilityLevel,
    pub code_cli_mcp: CapabilityLevel,
    pub usage_reporting: CapabilityLevel,
    pub rate_limit_reporting: CapabilityLevel,
    pub image_input: CapabilityLevel,
    pub local_or_private: CapabilityLevel,
    pub telemetry: CapabilityLevel,
}

impl ProviderCapabilities {
    pub fn native_api(_provider: &str) -> Self {
        Self {
            runtime: ProviderRuntime::NativeApi,
            native_tool_calling: CapabilityLevel::Full,
            code_cli_permissions: CapabilityLevel::Full,
            code_cli_hooks: CapabilityLevel::Full,
            code_cli_mcp: CapabilityLevel::Full,
            usage_reporting: CapabilityLevel::Full,
            rate_limit_reporting: CapabilityLevel::Full,
            image_input: CapabilityLevel::Full,
            local_or_private: CapabilityLevel::Unavailable,
            telemetry: CapabilityLevel::Full,
        }
    }

    pub fn custom_api() -> Self {
        Self {
            runtime: ProviderRuntime::CustomApi,
            native_tool_calling: CapabilityLevel::Partial,
            code_cli_permissions: CapabilityLevel::Full,
            code_cli_hooks: CapabilityLevel::Full,
            code_cli_mcp: CapabilityLevel::Full,
            usage_reporting: CapabilityLevel::Partial,
            rate_limit_reporting: CapabilityLevel::Partial,
            image_input: CapabilityLevel::Partial,
            local_or_private: CapabilityLevel::Full,
            telemetry: CapabilityLevel::Full,
        }
    }

    pub fn wrap_cli() -> Self {
        Self {
            runtime: ProviderRuntime::WrapCli,
            native_tool_calling: CapabilityLevel::Unavailable,
            code_cli_permissions: CapabilityLevel::Partial,
            code_cli_hooks: CapabilityLevel::Partial,
            code_cli_mcp: CapabilityLevel::Unavailable,
            usage_reporting: CapabilityLevel::Partial,
            rate_limit_reporting: CapabilityLevel::Unavailable,
            image_input: CapabilityLevel::Partial,
            local_or_private: CapabilityLevel::Partial,
            telemetry: CapabilityLevel::Partial,
        }
    }

    pub fn badge(&self) -> &'static str {
        self.runtime.badge()
    }
}

/// LLM API 스트림 이벤트
#[derive(Debug, Clone)]
pub enum StreamEvent {
    /// 텍스트 델타
    TextDelta { text: String },
    /// 사고 과정 델타
    ThinkingDelta { text: String },
    /// 도구 사용 요청 시작
    ToolUseStart { id: String, name: String },
    /// 도구 사용 입력 델타
    ToolUseInputDelta { id: String, delta: String },
    /// 도구 사용 완료
    ToolUseComplete {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// Tool telemetry reported by a managed external CLI agent.
    ExternalToolStart {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// Tool result telemetry reported by a managed external CLI agent.
    ExternalToolResult {
        id: String,
        name: String,
        summary: String,
        content: String,
        is_error: bool,
    },
    /// 사용량 정보
    Usage(TokenUsage),
    /// 공급자 rate-limit / quota telemetry
    RateLimits(RateLimitSnapshot),
    /// 응답 완료
    MessageStop { stop_reason: StopReason },
    /// 에러
    Error(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RateLimitSnapshot {
    pub provider: String,
    pub buckets: Vec<RateLimitBucket>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RateLimitBucket {
    pub name: String,
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub used_percent: Option<u8>,
    pub reset_after_secs: Option<u64>,
}

/// 토큰 사용량
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cache_read_tokens: Option<u32>,
    pub cache_creation_tokens: Option<u32>,
}

impl TokenUsage {
    pub fn accumulate(&mut self, other: &TokenUsage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        if let Some(v) = other.cache_read_tokens {
            *self.cache_read_tokens.get_or_insert(0) += v;
        }
        if let Some(v) = other.cache_creation_tokens {
            *self.cache_creation_tokens.get_or_insert(0) += v;
        }
    }
}

/// 응답 종료 이유
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
}

/// 완성 요청
#[derive(Debug, Clone)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ApiMessage>,
    pub system_prompt: String,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
    pub permission_mode: String,
    pub cwd: Option<PathBuf>,
}

/// API 메시지
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMessage {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

/// 메시지 역할
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

/// 이미지 소스 (Anthropic wire format).
///
/// Serializes as `{"type": "base64", "media_type": "image/png", "data": "..."}`,
/// matching the Anthropic Messages API image content block requirement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageSource {
    #[serde(rename = "type")]
    pub source_type: String,
    pub media_type: String,
    pub data: String,
}

impl ImageSource {
    pub fn base64(media_type: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            source_type: "base64".to_string(),
            media_type: media_type.into(),
            data: data.into(),
        }
    }
}

/// 콘텐츠 블록
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ContentBlock {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "image")]
    Image { source: ImageSource },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    #[serde(rename = "tool_result")]
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

impl ContentBlock {
    /// Convenience constructor: image block from base64 data + media type.
    pub fn image_base64(media_type: impl Into<String>, data: impl Into<String>) -> Self {
        ContentBlock::Image {
            source: ImageSource::base64(media_type, data),
        }
    }
}

/// 도구 정의 (API에 전달)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// 프로바이더 에러
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("rate limit: {retry_after_ms}ms 후 재시도")]
    RateLimit { retry_after_ms: u64 },

    #[error("max output tokens")]
    MaxOutputTokens,

    #[error("prompt too long")]
    PromptTooLong,

    #[error("인증 실패: {0}")]
    Authentication(String),

    #[error("네트워크 에러: {0}")]
    Network(#[from] reqwest::Error),

    #[error("API 에러: {status} - {message}")]
    Api { status: u16, message: String },

    #[error("파싱 에러: {0}")]
    Parse(String),

    #[error("알 수 없는 에러: {0}")]
    Other(String),
}

pub(crate) fn is_prompt_too_long_error(status: u16, message: &str) -> bool {
    if !matches!(status, 400 | 413 | 422) {
        return false;
    }

    let normalized = message.to_ascii_lowercase();
    normalized.contains("context_length_exceeded")
        || normalized.contains("maximum context")
        || normalized.contains("too many tokens")
        || prompt_marked_too_long(&normalized)
        || tokens_exceed_context(&normalized)
}

fn prompt_marked_too_long(message: &str) -> bool {
    message.contains("prompt") && message.contains("too long")
}

fn tokens_exceed_context(message: &str) -> bool {
    message.contains("tokens")
        && (message.contains("exceed") || message.contains("too long"))
        && (message.contains("context") || message.contains("limit") || message.contains("maximum"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_capability_badges_distinguish_runtime_ownership() {
        assert_eq!(ProviderCapabilities::native_api("openai").badge(), "NATIVE");
        assert_eq!(ProviderCapabilities::custom_api().badge(), "CUSTOM");
        assert_eq!(ProviderCapabilities::wrap_cli().badge(), "WRAP");
    }

    #[test]
    fn wrap_cli_capabilities_mark_code_cli_control_as_partial() {
        let caps = ProviderCapabilities::wrap_cli();

        assert_eq!(caps.native_tool_calling, CapabilityLevel::Unavailable);
        assert_eq!(caps.code_cli_permissions, CapabilityLevel::Partial);
        assert_eq!(caps.code_cli_hooks, CapabilityLevel::Partial);
        assert_eq!(caps.code_cli_mcp, CapabilityLevel::Unavailable);
    }

    #[test]
    fn image_block_serializes_anthropic_wire_format() {
        let block = ContentBlock::image_base64("image/png", "AAAA");
        let json = serde_json::to_value(&block).expect("serialize image block");
        assert_eq!(
            json,
            serde_json::json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": "image/png",
                    "data": "AAAA"
                }
            })
        );
    }

    #[test]
    fn text_block_serializes_unchanged() {
        let block = ContentBlock::Text { text: "hi".into() };
        let json = serde_json::to_value(&block).expect("serialize text block");
        assert_eq!(json, serde_json::json!({"type": "text", "text": "hi"}));
    }

    #[test]
    fn image_block_round_trips_via_json() {
        let block = ContentBlock::image_base64("image/jpeg", "ZZZ=");
        let json = serde_json::to_string(&block).expect("serialize");
        let parsed: ContentBlock = serde_json::from_str(&json).expect("deserialize");
        match parsed {
            ContentBlock::Image { source } => {
                assert_eq!(source.source_type, "base64");
                assert_eq!(source.media_type, "image/jpeg");
                assert_eq!(source.data, "ZZZ=");
            }
            _ => panic!("expected image block"),
        }
    }

    #[test]
    fn prompt_too_long_detection_accepts_provider_context_errors() {
        assert!(is_prompt_too_long_error(
            400,
            r#"{"error":{"code":"context_length_exceeded"}}"#
        ));
        assert!(is_prompt_too_long_error(
            400,
            "input tokens exceed the model context window"
        ));
        assert!(is_prompt_too_long_error(413, "prompt is too long"));
    }

    #[test]
    fn prompt_too_long_detection_rejects_unrelated_errors() {
        assert!(!is_prompt_too_long_error(401, "invalid api key"));
        assert!(!is_prompt_too_long_error(429, "rate limit exceeded"));
        assert!(!is_prompt_too_long_error(400, "invalid tool schema"));
    }
}
