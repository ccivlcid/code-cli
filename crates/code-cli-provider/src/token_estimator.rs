//! Conservative token estimation shared across provider and core crates.
//!
//! This is deliberately an estimator, not a tokenizer. The important property
//! for context management is consistency: UI, compaction, prompt packing, and
//! retry recovery must make decisions from the same approximation instead of
//! each subsystem inventing a different chars-per-token rule.

use crate::types::{ApiMessage, ContentBlock, ToolDefinition};

const ASCII_CHARS_PER_TOKEN: usize = 4;
/// Conservative per-image token cost used when the provider is unknown.
/// Vision pricing varies sharply by vendor: Anthropic charges ~1.5 k per
/// image regardless of size, OpenAI gpt-4o averages ~700 (detail-low 85,
/// detail-high ~170/tile + 85), Gemini ~258 per image. The conservative
/// default keeps unknown providers safe from underestimation; callers that
/// know the provider should use [`ImageTokenProfile::for_provider`] via the
/// `_with_profile` overloads to get a tighter estimate.
const IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE: usize = 1_500;
const IMAGE_TOKENS_PER_ATTACHMENT_OPENAI: usize = 700;
const IMAGE_TOKENS_PER_ATTACHMENT_GEMINI: usize = 258;
const TOOL_BLOCK_OVERHEAD_TOKENS: usize = 8;
/// Fallback per-tool cost used only when serializing the tool schema fails.
const TOOL_SCHEMA_FALLBACK_TOKENS_PER_TOOL: usize = 256;

/// Vision-token cost profile, used to adjust image token estimates per
/// provider. The default ([`ImageTokenProfile::Conservative`]) overestimates
/// for OpenAI/Gemini deliberately — callers without a provider hint pay the
/// safe but slightly inflated cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ImageTokenProfile {
    #[default]
    Conservative,
    Anthropic,
    OpenAi,
    Gemini,
}

impl ImageTokenProfile {
    /// Resolve the profile from a provider's [`LlmProvider::name`] string.
    /// Falls back to [`ImageTokenProfile::Conservative`] for unknown labels
    /// (custom OpenAI-compatible endpoints, third-party gateways, etc.).
    pub fn for_provider(name: &str) -> Self {
        match name {
            "anthropic" => Self::Anthropic,
            "openai" => Self::OpenAi,
            "gemini" => Self::Gemini,
            _ => Self::Conservative,
        }
    }

    fn tokens_per_image(self) -> usize {
        match self {
            Self::Conservative | Self::Anthropic => IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE,
            Self::OpenAi => IMAGE_TOKENS_PER_ATTACHMENT_OPENAI,
            Self::Gemini => IMAGE_TOKENS_PER_ATTACHMENT_GEMINI,
        }
    }
}

/// Estimate text tokens with a conservative bias for CJK/full-width text.
///
/// ASCII-ish text is approximated at four bytes per token. Dense scripts such
/// as Korean, Japanese, Chinese, and full-width forms are counted closer to one
/// token per scalar because treating them as four bytes per token allows too
/// much text into context windows.
pub fn estimate_text_tokens(text: &str) -> usize {
    let mut ascii_bytes = 0usize;
    let mut dense_chars = 0usize;
    let mut other_chars = 0usize;

    for ch in text.chars() {
        if ch.is_ascii() {
            ascii_bytes = ascii_bytes.saturating_add(ch.len_utf8());
        } else if is_dense_token_char(ch) {
            dense_chars = dense_chars.saturating_add(1);
        } else {
            other_chars = other_chars.saturating_add(1);
        }
    }

    ascii_bytes
        .div_ceil(ASCII_CHARS_PER_TOKEN)
        .saturating_add(dense_chars)
        .saturating_add(other_chars.saturating_mul(2).div_ceil(3))
}

/// Estimate the token cost of one code-cli content block using the
/// conservative image profile. Prefer [`estimate_content_block_tokens_with_profile`]
/// when the provider is known.
pub fn estimate_content_block_tokens(block: &ContentBlock) -> usize {
    estimate_content_block_tokens_with_profile(block, ImageTokenProfile::Conservative)
}

/// Estimate the token cost of one content block with a provider-specific
/// image cost. Non-image blocks use the same estimator regardless of profile.
pub fn estimate_content_block_tokens_with_profile(
    block: &ContentBlock,
    profile: ImageTokenProfile,
) -> usize {
    match block {
        ContentBlock::Text { text } => estimate_text_tokens(text),
        ContentBlock::Image { .. } => profile.tokens_per_image(),
        ContentBlock::ToolUse { name, input, .. } => estimate_text_tokens(name)
            .saturating_add(estimate_text_tokens(&input.to_string()))
            .saturating_add(TOOL_BLOCK_OVERHEAD_TOKENS),
        ContentBlock::ToolResult { content, .. } => {
            estimate_text_tokens(content).saturating_add(TOOL_BLOCK_OVERHEAD_TOKENS)
        }
    }
}

/// Estimate the token cost of structured conversation messages using the
/// conservative image profile.
pub fn estimate_message_tokens(messages: &[ApiMessage]) -> usize {
    estimate_message_tokens_with_profile(messages, ImageTokenProfile::Conservative)
}

/// Provider-aware variant of [`estimate_message_tokens`].
pub fn estimate_message_tokens_with_profile(
    messages: &[ApiMessage],
    profile: ImageTokenProfile,
) -> usize {
    messages
        .iter()
        .map(|message| {
            message
                .content
                .iter()
                .map(|block| estimate_content_block_tokens_with_profile(block, profile))
                .sum::<usize>()
        })
        .sum()
}

/// Estimate the token cost of native tool schemas.
pub fn estimate_tool_schema_tokens(tools: &[ToolDefinition]) -> usize {
    if tools.is_empty() {
        return 0;
    }

    match serde_json::to_string(tools) {
        Ok(json) => estimate_text_tokens(&json),
        Err(_) => tools
            .len()
            .saturating_mul(TOOL_SCHEMA_FALLBACK_TOKENS_PER_TOOL),
    }
}

fn is_dense_token_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF
            | 0x2E80..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ContentBlock, Role};

    #[test]
    fn cjk_text_estimates_more_conservatively_than_ascii() {
        let korean = "????? ???? ????? ???".repeat(100);
        let ascii = "context stays safe ".repeat(100);
        let dense_chars = korean.chars().filter(|ch| is_dense_token_char(*ch)).count();

        assert!(estimate_text_tokens(&korean) >= dense_chars);
        assert!(estimate_text_tokens(&korean) > estimate_text_tokens(&ascii));
    }

    #[test]
    fn message_estimate_counts_tool_payloads() {
        let messages = vec![ApiMessage {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: "toolu_1".to_string(),
                name: "Read".to_string(),
                input: serde_json::json!({"file_path":"src/main.rs"}),
            }],
        }];

        assert!(estimate_message_tokens(&messages) > estimate_text_tokens("Read"));
    }

    #[test]
    fn image_token_estimate_does_not_scale_with_base64_length() {
        // The previous estimator returned ~16 k tokens for a 64 KiB
        // screenshot because it treated base64 as ASCII text. That made
        // the very first attached image saturate the context-health
        // display at CRITICAL on every provider.
        use crate::types::ImageSource;

        let small = ContentBlock::Image {
            source: ImageSource {
                source_type: "base64".to_string(),
                media_type: "image/png".to_string(),
                data: "x".repeat(2_048),
            },
        };
        let huge = ContentBlock::Image {
            source: ImageSource {
                source_type: "base64".to_string(),
                media_type: "image/png".to_string(),
                data: "x".repeat(2_000_000),
            },
        };

        let small_tokens = estimate_content_block_tokens(&small);
        let huge_tokens = estimate_content_block_tokens(&huge);

        assert_eq!(small_tokens, IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE);
        assert_eq!(huge_tokens, IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE);
        assert!(
            huge_tokens < 5_000,
            "huge image must not blow past a typical vision budget; got {huge_tokens}"
        );
    }

    #[test]
    fn image_token_profile_uses_provider_specific_costs() {
        use crate::types::ImageSource;

        let block = ContentBlock::Image {
            source: ImageSource {
                source_type: "base64".to_string(),
                media_type: "image/png".to_string(),
                data: "x".repeat(4_096),
            },
        };

        let conservative =
            estimate_content_block_tokens_with_profile(&block, ImageTokenProfile::Conservative);
        let anthropic =
            estimate_content_block_tokens_with_profile(&block, ImageTokenProfile::Anthropic);
        let openai = estimate_content_block_tokens_with_profile(&block, ImageTokenProfile::OpenAi);
        let gemini = estimate_content_block_tokens_with_profile(&block, ImageTokenProfile::Gemini);

        assert_eq!(conservative, IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE);
        assert_eq!(anthropic, IMAGE_TOKENS_PER_ATTACHMENT_CONSERVATIVE);
        // OpenAI and Gemini are tighter than the conservative default.
        assert!(openai < conservative);
        assert!(gemini < openai);
    }

    #[test]
    fn image_token_profile_resolves_known_provider_names() {
        assert_eq!(
            ImageTokenProfile::for_provider("anthropic"),
            ImageTokenProfile::Anthropic
        );
        assert_eq!(
            ImageTokenProfile::for_provider("openai"),
            ImageTokenProfile::OpenAi
        );
        assert_eq!(
            ImageTokenProfile::for_provider("gemini"),
            ImageTokenProfile::Gemini
        );
        // Custom or unknown labels stay on the conservative default rather
        // than guessing — local Ollama / vLLM / private gateways need the
        // safe overestimate until the user configures otherwise.
        assert_eq!(
            ImageTokenProfile::for_provider("custom"),
            ImageTokenProfile::Conservative
        );
        assert_eq!(
            ImageTokenProfile::for_provider("ollama"),
            ImageTokenProfile::Conservative
        );
    }
}
