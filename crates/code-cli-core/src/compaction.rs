use futures::StreamExt;
use std::sync::Arc;

use code_cli_provider::{
    ApiMessage, CompletionRequest, ContentBlock, LlmProvider, Role, StreamEvent,
};

const SUMMARY_MAX_OUTPUT_TOKENS: u32 = 4096;
/// Number of recent message pairs (user + assistant) preserved verbatim
/// when compaction runs proactively (auto, hard, manual `/compact`). Higher
/// values keep more of the active working window raw at the cost of less
/// budget freed per compaction. Prompt-too-long recovery uses its own
/// smaller value at the call site because the conversation is already past
/// the model's input limit at that point.
pub const AUTO_COMPACT_KEEP_RECENT: usize = 6;
const SUMMARY_PROMPT_MIN_CHARS: usize = 8 * 1024;
// 1M-token Opus / Gemini sessions exceed the previous 128 KB cap by an order
// of magnitude, which silently truncated summary inputs and produced shallow
// summaries. 512 KB worst-cases at ~128 k tokens — still well under any
// supported window — and only rises that high when the active input budget
// itself does, so smaller models keep their previous footprint.
const SUMMARY_PROMPT_MAX_CHARS: usize = 512 * 1024;
const TRUNCATED_MARKER: &str = "\n[truncated]";

/// Truncate a string at a safe UTF-8 char boundary.
pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

/// Estimate token count for messages using the shared provider/core estimator.
pub fn estimate_tokens(messages: &[ApiMessage]) -> usize {
    code_cli_provider::estimate_message_tokens(messages)
}

/// Check if compaction is needed based on estimated token usage
pub fn should_compact(messages: &[ApiMessage], context_window: u32, max_output: u32) -> bool {
    let trigger = crate::context_budget::request_threshold_tokens(context_window, max_output, 80);
    estimate_tokens(messages) >= trigger
}

/// Compact conversation by summarizing older messages.
/// Keeps the last `keep_recent` message pairs intact.
pub async fn compact_messages(
    messages: &[ApiMessage],
    provider: &Arc<dyn LlmProvider>,
    model: &str,
    keep_recent: usize,
) -> anyhow::Result<Vec<ApiMessage>> {
    let mut compacted = compact_messages_by_summary(messages, provider, model, keep_recent).await?;
    trim_messages_to_model_budget(&mut compacted, provider, model);
    Ok(compacted)
}

async fn compact_messages_by_summary(
    messages: &[ApiMessage],
    provider: &Arc<dyn LlmProvider>,
    model: &str,
    keep_recent: usize,
) -> anyhow::Result<Vec<ApiMessage>> {
    if messages.len() <= keep_recent * 2 {
        return Ok(messages.to_vec());
    }

    let split_point = messages.len().saturating_sub(keep_recent * 2);
    let to_summarize = &messages[..split_point];
    let to_keep = &messages[split_point..];

    let summary_prompt =
        build_summary_prompt(to_summarize, summary_prompt_budget_chars(provider, model));

    let request = CompletionRequest {
        model: model.to_string(),
        messages: vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: summary_prompt,
            }],
        }],
        system_prompt: "You are a conversation summarizer. Produce a concise but complete summary."
            .to_string(),
        tools: vec![],
        max_tokens: crate::context_budget::safe_max_output_tokens(
            provider.context_window(model),
            SUMMARY_MAX_OUTPUT_TOKENS,
        ),
        temperature: Some(0.0),
        permission_mode: "bypass".to_string(),
        cwd: None,
    };

    let stream = provider.stream_completion(request).await?;
    let mut stream = std::pin::pin!(stream);
    let mut summary_text = String::new();

    while let Some(event) = stream.next().await {
        if let Ok(StreamEvent::TextDelta { text }) = event {
            summary_text.push_str(&text);
        }
    }

    if summary_text.trim().is_empty() {
        anyhow::bail!("compaction summary was empty");
    }

    let mut compacted = Vec::new();

    compacted.push(ApiMessage {
        role: Role::User,
        content: vec![ContentBlock::Text {
            text: format!(
                "[Conversation Summary - {} earlier messages compacted]\n\n{}",
                to_summarize.len(),
                summary_text
            ),
        }],
    });

    compacted.push(ApiMessage {
        role: Role::Assistant,
        content: vec![ContentBlock::Text {
            text: "Understood. I have the context from the conversation summary. Continuing from where we left off.".to_string(),
        }],
    });

    compacted.extend_from_slice(to_keep);

    Ok(compacted)
}

fn trim_messages_to_model_budget(
    messages: &mut [ApiMessage],
    provider: &Arc<dyn LlmProvider>,
    model: &str,
) {
    let budget = crate::context_budget::active_input_budget(
        provider.context_window(model),
        provider.max_output_tokens(model),
    )
    .saturating_mul(8)
        / 10;
    trim_messages_to_token_budget(messages, budget.max(1024));
}

pub fn trim_messages_to_token_budget(messages: &mut [ApiMessage], budget_tokens: usize) -> bool {
    let mut changed = false;
    while estimate_tokens(messages) > budget_tokens {
        let Some(target) = largest_trimmable_block(messages) else {
            return changed;
        };
        if !trim_block(messages, target, budget_tokens) {
            return changed;
        }
        changed = true;
    }
    changed
}

fn largest_trimmable_block(messages: &[ApiMessage]) -> Option<(usize, usize)> {
    messages
        .iter()
        .enumerate()
        .flat_map(|(msg_idx, msg)| trimmable_blocks(msg_idx, msg))
        .max_by_key(|(_, _, len)| *len)
        .map(|(msg_idx, block_idx, _)| (msg_idx, block_idx))
}

fn trimmable_blocks(msg_idx: usize, msg: &ApiMessage) -> Vec<(usize, usize, usize)> {
    msg.content
        .iter()
        .enumerate()
        .filter_map(|(block_idx, block)| {
            let len = trimmable_len(block);
            (len > 4096).then_some((msg_idx, block_idx, len))
        })
        .collect()
}

fn trimmable_len(block: &ContentBlock) -> usize {
    match block {
        ContentBlock::Text { text } => text.len(),
        ContentBlock::ToolResult { content, .. } => content.len(),
        ContentBlock::ToolUse { .. } => 0,
        // Image blocks should not be silently truncated mid-base64; treat as
        // non-trimmable so compaction drops/summarizes other blocks first.
        ContentBlock::Image { .. } => 0,
    }
}

fn trim_block(messages: &mut [ApiMessage], target: (usize, usize), budget_tokens: usize) -> bool {
    let over_tokens = estimate_tokens(messages).saturating_sub(budget_tokens);
    if over_tokens == 0 {
        return false;
    }
    let block = &mut messages[target.0].content[target.1];
    match block {
        ContentBlock::Text { text } => trim_string(text, over_tokens),
        ContentBlock::ToolResult { content, .. } => trim_string(content, over_tokens),
        ContentBlock::ToolUse { .. } => false,
        ContentBlock::Image { .. } => false,
    }
}

fn trim_string(text: &mut String, over_tokens: usize) -> bool {
    let current_bytes = text.len();
    if current_bytes <= 4096 {
        return false;
    }
    // Scale byte reduction by this block's own char density rather than
    // assuming 4 bytes per token everywhere. ASCII tool output shrinks
    // ~4 bytes per token; Korean/CJK shrinks ~1 byte per dense token.
    // The previous `over_tokens * 4` formula trimmed CJK ~4× too aggressively
    // and under-recovered budget on dense binary logs.
    let current_tokens = code_cli_provider::estimate_text_tokens(text).max(1);
    let trim_ratio = (over_tokens as f64 / current_tokens as f64).min(1.0);
    let bytes_to_drop = ((current_bytes as f64) * trim_ratio).ceil() as usize;
    let keep = current_bytes
        .saturating_sub(bytes_to_drop.saturating_add(4096))
        .clamp(1024, current_bytes.saturating_sub(1));
    let preview = truncate_utf8(text, keep);
    *text = format!(
        "{}\n\n[Content truncated to recover from context overflow; omitted about {} bytes.]",
        preview,
        current_bytes.saturating_sub(keep)
    );
    true
}

/// Merge a compaction result back into a live conversation snapshot.
///
/// The LLM call runs without holding the message lock, so new messages may
/// appear after `snapshot` was cloned. If the live conversation still starts
/// with the same snapshot, keep those appended messages after the compacted
/// prefix. If the prefix changed, the caller should skip applying compaction.
pub fn merge_compaction_result(
    snapshot: &[ApiMessage],
    compacted: Vec<ApiMessage>,
    current: &[ApiMessage],
) -> Option<Vec<ApiMessage>> {
    if current.len() < snapshot.len() || !messages_match_prefix(current, snapshot) {
        return None;
    }

    let mut merged = compacted;
    merged.extend_from_slice(&current[snapshot.len()..]);
    Some(merged)
}

fn messages_match_prefix(current: &[ApiMessage], snapshot: &[ApiMessage]) -> bool {
    current
        .iter()
        .zip(snapshot)
        .all(|(current, snapshot)| api_messages_equal(current, snapshot))
}

fn api_messages_equal(left: &ApiMessage, right: &ApiMessage) -> bool {
    left.role == right.role
        && left.content.len() == right.content.len()
        && left
            .content
            .iter()
            .zip(&right.content)
            .all(|(left, right)| content_blocks_equal(left, right))
}

fn content_blocks_equal(left: &ContentBlock, right: &ContentBlock) -> bool {
    match (left, right) {
        (ContentBlock::Text { text: left }, ContentBlock::Text { text: right }) => left == right,
        (ContentBlock::Image { source: left }, ContentBlock::Image { source: right }) => {
            left.source_type == right.source_type
                && left.media_type == right.media_type
                && left.data == right.data
        }
        (
            ContentBlock::ToolUse {
                id: left_id,
                name: left_name,
                input: left_input,
            },
            ContentBlock::ToolUse {
                id: right_id,
                name: right_name,
                input: right_input,
            },
        ) => left_id == right_id && left_name == right_name && left_input == right_input,
        (
            ContentBlock::ToolResult {
                tool_use_id: left_id,
                content: left_content,
                is_error: left_error,
            },
            ContentBlock::ToolResult {
                tool_use_id: right_id,
                content: right_content,
                is_error: right_error,
            },
        ) => left_id == right_id && left_content == right_content && left_error == right_error,
        _ => false,
    }
}

fn summary_prompt_budget_chars(provider: &Arc<dyn LlmProvider>, model: &str) -> usize {
    // Convert the active input *token* budget to a byte budget for prompt
    // assembly. Worst-case density (Korean / CJK) is ~3 UTF-8 bytes per
    // token, so a `* 3` factor keeps the resulting prompt within the
    // model's input window even on Korean-heavy sessions. The previous
    // `* 4` factor matched ASCII exactly but over-budgeted CJK by ~33%,
    // letting the summary prompt exceed the model's actual limit.
    crate::context_budget::active_input_budget(
        provider.context_window(model),
        SUMMARY_MAX_OUTPUT_TOKENS,
    )
    .saturating_mul(3)
    .saturating_mul(8)
    .saturating_div(10)
    .clamp(SUMMARY_PROMPT_MIN_CHARS, SUMMARY_PROMPT_MAX_CHARS)
}

fn build_summary_prompt(messages: &[ApiMessage], budget_chars: usize) -> String {
    let mut prompt = String::from(include_str!("../prompts/compaction.md"));
    prompt.push_str("\n--- CONVERSATION ---\n\n");
    let mut remaining = budget_chars.saturating_sub(prompt.len());

    for msg in messages {
        if remaining == 0 {
            break;
        }
        let role_label = role_label(&msg.role);
        for block in &msg.content {
            if !push_summary_block(&mut prompt, &mut remaining, role_label, block) {
                break;
            }
        }
    }

    prompt
}

fn role_label(role: &Role) -> &'static str {
    match role {
        Role::User => "User",
        Role::Assistant => "Assistant",
    }
}

fn push_summary_block(
    prompt: &mut String,
    remaining: &mut usize,
    role_label: &str,
    block: &ContentBlock,
) -> bool {
    match block {
        ContentBlock::Text { text } => {
            push_budgeted(prompt, remaining, &format!("[{}]: ", role_label))
                && push_budgeted(prompt, remaining, text)
                && push_budgeted(prompt, remaining, "\n\n")
        }
        ContentBlock::Image { source } => push_image_summary(prompt, remaining, role_label, source),
        ContentBlock::ToolUse { name, input, .. } => {
            push_tool_use_summary(prompt, remaining, role_label, name, input)
        }
        ContentBlock::ToolResult {
            content, is_error, ..
        } => push_tool_result_summary(prompt, remaining, content, *is_error),
    }
}

fn push_image_summary(
    prompt: &mut String,
    remaining: &mut usize,
    role_label: &str,
    source: &code_cli_provider::ImageSource,
) -> bool {
    let raw_bytes = source.data.len().saturating_mul(3) / 4;
    push_budgeted(
        prompt,
        remaining,
        &format!(
            "[{} attached image: {}, {} bytes]\n\n",
            role_label, source.media_type, raw_bytes
        ),
    )
}

fn push_tool_use_summary(
    prompt: &mut String,
    remaining: &mut usize,
    role_label: &str,
    name: &str,
    input: &serde_json::Value,
) -> bool {
    let input_str = input.to_string();
    let truncated = truncate_utf8(&input_str, 500);
    push_budgeted(
        prompt,
        remaining,
        &format!("[{} used tool {}]: {}\n\n", role_label, name, truncated),
    )
}

fn push_tool_result_summary(
    prompt: &mut String,
    remaining: &mut usize,
    content: &str,
    is_error: bool,
) -> bool {
    let prefix = if is_error { "ERROR" } else { "Result" };
    let truncated = truncate_utf8(content, 1000);
    push_budgeted(
        prompt,
        remaining,
        &format!("[Tool {}]: {}\n\n", prefix, truncated),
    )
}

fn push_budgeted(prompt: &mut String, remaining: &mut usize, text: &str) -> bool {
    if text.len() <= *remaining {
        prompt.push_str(text);
        *remaining -= text.len();
        return true;
    }
    push_truncated(prompt, *remaining, text);
    *remaining = 0;
    false
}

fn push_truncated(prompt: &mut String, budget: usize, text: &str) {
    if budget == 0 {
        return;
    }
    let suffix = if budget > TRUNCATED_MARKER.len() {
        TRUNCATED_MARKER
    } else {
        ""
    };
    let prefix_budget = budget.saturating_sub(suffix.len());
    prompt.push_str(utf8_prefix(text, prefix_budget));
    prompt.push_str(suffix);
}

fn utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_provider::{
        CompletionRequest, ProviderError, StopReason, StreamEvent, StreamResult,
    };

    struct EmptySummaryProvider;

    /// Provider that always returns the same fixed summary text. Used by
    /// long-session compaction tests so the engine path is exercised
    /// end-to-end without hitting a real model.
    struct FixedSummaryProvider {
        summary: &'static str,
    }

    #[async_trait::async_trait]
    impl LlmProvider for FixedSummaryProvider {
        fn name(&self) -> &str {
            "fixed-summary"
        }

        async fn stream_completion(
            &self,
            _request: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            let summary = self.summary.to_string();
            Ok(Box::pin(futures::stream::iter(vec![
                Ok(StreamEvent::TextDelta { text: summary }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::EndTurn,
                }),
            ])))
        }

        fn context_window(&self, _model: &str) -> u32 {
            200_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            8_192
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for EmptySummaryProvider {
        fn name(&self) -> &str {
            "empty-summary"
        }

        async fn stream_completion(
            &self,
            _request: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            Ok(Box::pin(futures::stream::empty()))
        }

        fn context_window(&self, _model: &str) -> u32 {
            100_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            4_096
        }
    }

    fn text_message(role: Role, text: &str) -> ApiMessage {
        ApiMessage {
            role,
            content: vec![ContentBlock::Text {
                text: text.to_string(),
            }],
        }
    }

    #[tokio::test]
    async fn compact_messages_rejects_empty_summary_without_dropping_context() {
        let messages = vec![
            text_message(Role::User, "old question 1"),
            text_message(Role::Assistant, "old answer 1"),
            text_message(Role::User, "old question 2"),
            text_message(Role::Assistant, "old answer 2"),
            text_message(Role::User, "recent question"),
            text_message(Role::Assistant, "recent answer"),
        ];
        let provider: Arc<dyn LlmProvider> = Arc::new(EmptySummaryProvider);

        let err = compact_messages(&messages, &provider, "test-model", 1)
            .await
            .unwrap_err();

        assert!(err.to_string().contains("compaction summary was empty"));
    }

    #[test]
    fn merge_compaction_result_preserves_messages_added_after_snapshot() {
        let snapshot = vec![
            text_message(Role::User, "old question"),
            text_message(Role::Assistant, "old answer"),
        ];
        let compacted = vec![text_message(Role::User, "summary")];
        let mut current = snapshot.clone();
        current.push(text_message(Role::User, "new question"));

        let merged = merge_compaction_result(&snapshot, compacted, &current).unwrap();

        assert_eq!(merged.len(), 2);
        assert!(api_messages_equal(
            &merged[0],
            &text_message(Role::User, "summary")
        ));
        assert!(api_messages_equal(
            &merged[1],
            &text_message(Role::User, "new question")
        ));
    }

    #[test]
    fn merge_compaction_result_rejects_changed_snapshot_prefix() {
        let snapshot = vec![text_message(Role::User, "old question")];
        let compacted = vec![text_message(Role::User, "summary")];
        let current = vec![text_message(Role::User, "different session")];

        assert!(merge_compaction_result(&snapshot, compacted, &current).is_none());
    }

    #[test]
    fn trim_messages_to_token_budget_truncates_single_large_tool_result() {
        let mut messages = vec![
            text_message(Role::User, "run command"),
            ApiMessage {
                role: Role::Assistant,
                content: vec![ContentBlock::ToolUse {
                    id: "toolu_1".to_string(),
                    name: "Bash".to_string(),
                    input: serde_json::json!({ "command": "big-output" }),
                }],
            },
            ApiMessage {
                role: Role::User,
                content: vec![ContentBlock::ToolResult {
                    tool_use_id: "toolu_1".to_string(),
                    content: "x".repeat(50_000),
                    is_error: false,
                }],
            },
        ];

        assert!(trim_messages_to_token_budget(&mut messages, 1_500));
        assert!(estimate_tokens(&messages) <= 1_500);
        let ContentBlock::ToolResult { content, .. } = &messages[2].content[0] else {
            let success = false;
            assert!(success, "expected tool result");
            return;
        };
        assert!(content.contains("Content truncated"));
    }

    #[test]
    fn summary_prompt_respects_budget_for_large_text_blocks() {
        let messages = vec![text_message(Role::User, &"x".repeat(50_000))];

        let prompt = build_summary_prompt(&messages, 4_096);

        assert!(prompt.len() <= 4_096);
        assert!(prompt.contains(TRUNCATED_MARKER.trim()));
    }

    #[test]
    fn trim_messages_keeps_more_cjk_than_chars_times_four_formula_did() {
        // 50_000 bytes of Korean Hangul is ~16_667 dense chars and the
        // estimator counts each as one token. With a 6_000-token budget the
        // legacy `over_tokens * 4` formula collapsed the block to the
        // 1_024-byte minimum (6× more aggressive than necessary). The
        // density-aware formula must keep enough bytes to land just under
        // the budget without reaching the minimum floor.
        let block = "한".repeat(16_667);
        let mut messages = vec![text_message(Role::User, &block)];

        let estimated = estimate_tokens(&messages);
        assert!(estimated > 6_000);

        assert!(trim_messages_to_token_budget(&mut messages, 6_000));
        assert!(estimate_tokens(&messages) <= 6_000);

        let ContentBlock::Text { text } = &messages[0].content[0] else {
            unreachable!("test seeded a text block")
        };
        // The legacy formula would land at ~1024 bytes (the minimum keep
        // floor) for this input. The density-aware formula keeps several
        // KB of original content because it does not overshoot.
        assert!(
            text.len() > 4_000,
            "expected density-aware trim to retain > 4 KB, got {} bytes",
            text.len()
        );
    }

    #[test]
    fn trim_messages_does_not_undertrim_dense_ascii_logs() {
        // Two ASCII blocks. Together they are over budget. The trimmer
        // must converge — no infinite loop, final estimate within budget.
        let mut messages = vec![
            text_message(Role::User, &"a".repeat(40_000)),
            text_message(Role::Assistant, &"b".repeat(40_000)),
        ];

        assert!(trim_messages_to_token_budget(&mut messages, 5_000));
        assert!(estimate_tokens(&messages) <= 5_000);
    }

    /// Long-session regression: simulate a 100-turn conversation (200
    /// messages) and verify `compact_messages` keeps the most-recent
    /// `keep_recent` pairs verbatim. Older messages must be replaced by a
    /// single user-role summary block; recent messages must be byte-equal
    /// to the input tail. Catches regressions where a bad split point
    /// either drops or duplicates the working-window slice.
    #[tokio::test]
    async fn compact_messages_preserves_recent_pairs_verbatim_in_long_session() {
        const KEEP_RECENT: usize = 6;
        const TOTAL_PAIRS: usize = 100;

        let mut messages = Vec::with_capacity(TOTAL_PAIRS * 2);
        for n in 0..TOTAL_PAIRS {
            messages.push(text_message(Role::User, &format!("user message {n}")));
            messages.push(text_message(
                Role::Assistant,
                &format!("assistant reply {n}"),
            ));
        }
        let provider: Arc<dyn LlmProvider> = Arc::new(FixedSummaryProvider {
            summary: "[summary of older history]",
        });

        let compacted = compact_messages(&messages, &provider, "test-model", KEEP_RECENT)
            .await
            .expect("compaction should succeed");

        // Result shape: User-summary + Assistant-ack + KEEP_RECENT * 2 verbatim recent.
        assert_eq!(
            compacted.len(),
            2 + KEEP_RECENT * 2,
            "expected summary + ack + {} recent messages",
            KEEP_RECENT * 2
        );

        // First two messages are the summary preamble (User summary + Assistant ack).
        assert_eq!(compacted[0].role, Role::User);
        assert_eq!(compacted[1].role, Role::Assistant);
        if let ContentBlock::Text { text } = &compacted[0].content[0] {
            assert!(
                text.contains("[summary of older history]"),
                "summary block should embed the model output"
            );
        } else {
            panic!("summary block should be a text content block");
        }

        // Recent tail must match input tail byte-for-byte.
        let recent_input = &messages[messages.len() - KEEP_RECENT * 2..];
        let recent_output = &compacted[2..];
        assert_eq!(
            recent_input.len(),
            recent_output.len(),
            "recent slice length mismatch"
        );
        for (idx, (orig, kept)) in recent_input.iter().zip(recent_output.iter()).enumerate() {
            assert_eq!(orig.role, kept.role, "role drift at recent[{idx}]");
            let (ContentBlock::Text { text: orig_text }, ContentBlock::Text { text: kept_text }) =
                (&orig.content[0], &kept.content[0])
            else {
                panic!("recent message {idx} should be a text block");
            };
            assert_eq!(orig_text, kept_text, "text drift at recent[{idx}]");
        }
    }

    /// `compact_messages` is invariant under repeat compaction once the
    /// session is short enough to fit the keep window: short inputs pass
    /// through unchanged. Catches regressions where idle compaction
    /// rebuilds or duplicates the message list.
    #[tokio::test]
    async fn compact_messages_is_a_noop_when_input_already_fits_keep_window() {
        const KEEP_RECENT: usize = 3;
        let messages = vec![
            text_message(Role::User, "q1"),
            text_message(Role::Assistant, "a1"),
            text_message(Role::User, "q2"),
            text_message(Role::Assistant, "a2"),
            text_message(Role::User, "q3"),
            text_message(Role::Assistant, "a3"),
        ];
        let provider: Arc<dyn LlmProvider> = Arc::new(FixedSummaryProvider {
            summary: "[unused]",
        });

        let compacted = compact_messages(&messages, &provider, "test-model", KEEP_RECENT)
            .await
            .expect("compaction should be a no-op when input already fits");

        assert_eq!(compacted.len(), messages.len());
        for (orig, out) in messages.iter().zip(compacted.iter()) {
            assert_eq!(orig.role, out.role);
            let (ContentBlock::Text { text: orig_text }, ContentBlock::Text { text: out_text }) =
                (&orig.content[0], &out.content[0])
            else {
                panic!("text block expected");
            };
            assert_eq!(orig_text, out_text);
        }
    }
}
