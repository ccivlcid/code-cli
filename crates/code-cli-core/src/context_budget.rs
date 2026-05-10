use code_cli_provider::{
    ApiMessage, ImageTokenProfile, ToolDefinition, context_overrides,
    estimate_message_tokens_with_profile, estimate_text_tokens as estimate_text_tokens_shared,
    estimate_tool_schema_tokens,
};

const REQUEST_OVERHEAD_TOKENS: usize = 64;

/// Context-usage thresholds. UI status labels and auto-compaction triggers
/// share these so the displayed health bucket cannot drift from the
/// percentage at which compaction actually fires.
pub const HEALTH_WARN_PERCENT: usize = 60;
pub const AUTO_COMPACT_PERCENT: usize = 80;
pub const HARD_COMPACT_PERCENT: usize = 90;

/// Classification of context-window pressure shared by the TUI status row
/// and any caller that wants to mirror auto-compaction triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextHealth {
    Ok,
    Warn,
    High,
    Critical,
}

impl ContextHealth {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::High => "HIGH",
            Self::Critical => "CRITICAL",
        }
    }
}

/// Classify pressure as `used / budget`. Treats a zero budget as critical so
/// an unconfigured provider still surfaces the issue instead of reading as
/// healthy.
///
/// The boundary test uses the same `used >= budget * percent / 100` form as
/// [`should_compact_request`] so integer truncation cannot put the displayed
/// status one bucket below the threshold that just triggered auto-compaction.
pub fn classify_context_health(used: usize, budget: usize) -> ContextHealth {
    if budget == 0 {
        return ContextHealth::Critical;
    }
    let critical_floor = budget.saturating_mul(HARD_COMPACT_PERCENT) / 100;
    let high_floor = budget.saturating_mul(AUTO_COMPACT_PERCENT) / 100;
    let warn_floor = budget.saturating_mul(HEALTH_WARN_PERCENT) / 100;
    if used >= critical_floor {
        ContextHealth::Critical
    } else if used >= high_floor {
        ContextHealth::High
    } else if used >= warn_floor {
        ContextHealth::Warn
    } else {
        ContextHealth::Ok
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestTokenEstimate {
    pub overhead_tokens: usize,
    pub system_tokens: usize,
    pub message_tokens: usize,
    pub tool_tokens: usize,
}

impl RequestTokenEstimate {
    pub fn total_tokens(self) -> usize {
        self.overhead_tokens
            .saturating_add(self.system_tokens)
            .saturating_add(self.message_tokens)
            .saturating_add(self.tool_tokens)
    }
}

pub fn safe_max_output_tokens(context_window: u32, requested_max_output: u32) -> u32 {
    let context = context_window.max(1);
    let requested = requested_max_output.max(1);
    if requested >= context {
        return (context / 2).max(1);
    }
    requested
}

pub fn managed_max_output_tokens(context_window: u32, requested_max_output: u32) -> u32 {
    let safe = safe_max_output_tokens(context_window, requested_max_output);
    safe.min(output_cap_tokens()).max(1)
}

pub fn effective_input_budget(context_window: u32, requested_max_output: u32) -> usize {
    let context = context_window.max(1);
    let output = safe_max_output_tokens(context, requested_max_output);
    context.saturating_sub(output) as usize
}

pub fn active_input_budget(context_window: u32, requested_max_output: u32) -> usize {
    active_input_budget_with_cap(
        context_window,
        managed_max_output_tokens(context_window, requested_max_output),
        active_input_cap_tokens(),
    )
}

fn active_input_budget_with_cap(
    context_window: u32,
    managed_max_output: u32,
    active_input_cap: usize,
) -> usize {
    let provider_input = context_window
        .max(1)
        .saturating_sub(managed_max_output.max(1)) as usize;
    provider_input.min(active_input_cap.max(1))
}

pub fn request_threshold_tokens(
    context_window: u32,
    requested_max_output: u32,
    percent: usize,
) -> usize {
    active_input_budget(context_window, requested_max_output).saturating_mul(percent) / 100
}

pub fn should_compact_request(
    estimated_request_tokens: usize,
    context_window: u32,
    requested_max_output: u32,
    percent: usize,
) -> bool {
    let threshold = request_threshold_tokens(context_window, requested_max_output, percent);
    threshold == 0 || estimated_request_tokens >= threshold
}

pub fn estimate_completion_request_tokens(
    messages: &[ApiMessage],
    system_prompt: &str,
    tools: &[ToolDefinition],
) -> usize {
    estimate_completion_request_breakdown(messages, system_prompt, tools).total_tokens()
}

pub fn estimate_completion_request_breakdown(
    messages: &[ApiMessage],
    system_prompt: &str,
    tools: &[ToolDefinition],
) -> RequestTokenEstimate {
    estimate_completion_request_breakdown_with_profile(
        messages,
        system_prompt,
        tools,
        ImageTokenProfile::Conservative,
    )
}

/// Provider-aware variant of [`estimate_completion_request_breakdown`].
/// Use this when the provider is known so image-bearing messages are sized
/// against the provider's actual vision token cost instead of the
/// safety-first conservative default.
pub fn estimate_completion_request_breakdown_with_profile(
    messages: &[ApiMessage],
    system_prompt: &str,
    tools: &[ToolDefinition],
    profile: ImageTokenProfile,
) -> RequestTokenEstimate {
    RequestTokenEstimate {
        overhead_tokens: REQUEST_OVERHEAD_TOKENS,
        system_tokens: estimate_text_tokens(system_prompt),
        message_tokens: estimate_message_tokens_with_profile(messages, profile),
        tool_tokens: estimate_tool_schema_tokens(tools),
    }
}

fn estimate_text_tokens(text: &str) -> usize {
    estimate_text_tokens_shared(text)
}

fn active_input_cap_tokens() -> usize {
    // Native / Custom API path: code-cli pays the bill and longer prompts
    // hit attention-quality cliffs on most models, so when the user has
    // not set an explicit mode we keep the conservative default. WRAP CLI
    // applies its own fallthrough (model's native window) at the call
    // site in `cli.rs::active_cli_input_budget`.
    context_overrides::active_input_cap_tokens().unwrap_or(context_overrides::DEFAULT_INPUT_TOKENS)
}

fn output_cap_tokens() -> u32 {
    context_overrides::output_cap_tokens()
}

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_provider::{ContentBlock, Role};

    #[test]
    fn safe_max_output_caps_invalid_provider_limits() {
        assert_eq!(safe_max_output_tokens(8_192, 16_384), 4_096);
        assert_eq!(safe_max_output_tokens(128_000, 16_384), 16_384);
    }

    #[test]
    fn managed_max_output_caps_large_provider_defaults() {
        assert_eq!(managed_max_output_tokens(1_000_000, 128_000), 16_384);
        assert_eq!(managed_max_output_tokens(8_192, 16_384), 4_096);
    }

    #[test]
    fn active_input_budget_keeps_large_windows_fast_by_default() {
        assert_eq!(
            active_input_budget_with_cap(1_000_000, 16_384, 64_000),
            64_000
        );
        assert_eq!(active_input_budget_with_cap(32_000, 16_384, 64_000), 15_616);
    }

    #[test]
    fn request_estimate_includes_system_prompt_and_tools() {
        let messages = vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "hello".to_string(),
            }],
        }];
        let tools = vec![ToolDefinition {
            name: "Read".to_string(),
            description: "read files".to_string(),
            input_schema: serde_json::json!({"type": "object"}),
        }];

        let base = estimate_completion_request_tokens(&messages, "", &[]);
        let with_prompt = estimate_completion_request_tokens(&messages, &"x".repeat(400), &[]);
        let with_tools = estimate_completion_request_tokens(&messages, "", &tools);

        assert!(with_prompt > base);
        assert!(with_tools > base);

        let breakdown = estimate_completion_request_breakdown(&messages, &"x".repeat(400), &tools);
        assert_eq!(
            breakdown.total_tokens(),
            estimate_completion_request_tokens(&messages, &"x".repeat(400), &tools)
        );
        assert!(breakdown.overhead_tokens > 0);
        assert!(breakdown.system_tokens > 0);
        assert!(breakdown.message_tokens > 0);
        assert!(breakdown.tool_tokens > 0);
    }

    #[test]
    fn request_estimate_is_conservative_for_korean_text() {
        let korean = "컨텍스트가 길어져도 안전해야 합니다.".repeat(100);
        let ascii = "context stays safe ".repeat(100);
        let dense_chars = korean.chars().filter(|ch| !ch.is_ascii()).count();

        assert!(estimate_text_tokens(&korean) >= dense_chars);
        assert!(estimate_text_tokens(&korean) > estimate_text_tokens(&ascii));
    }

    #[test]
    fn should_compact_uses_effective_input_budget() {
        assert!(should_compact_request(3_400, 8_192, 4_096, 80));
        assert!(!should_compact_request(3_000, 8_192, 4_096, 80));
    }

    #[test]
    fn should_compact_uses_active_budget_for_large_context_models() {
        assert!(should_compact_request(52_000, 1_000_000, 128_000, 80));
        assert!(!should_compact_request(40_000, 1_000_000, 128_000, 80));
    }

    #[test]
    fn classify_context_health_uses_shared_thresholds() {
        let budget = 1_000;
        assert_eq!(classify_context_health(0, budget), ContextHealth::Ok);
        assert_eq!(classify_context_health(599, budget), ContextHealth::Ok);
        assert_eq!(classify_context_health(600, budget), ContextHealth::Warn);
        assert_eq!(classify_context_health(799, budget), ContextHealth::Warn);
        assert_eq!(classify_context_health(800, budget), ContextHealth::High);
        assert_eq!(classify_context_health(899, budget), ContextHealth::High);
        assert_eq!(
            classify_context_health(900, budget),
            ContextHealth::Critical
        );
        assert_eq!(
            classify_context_health(10_000, budget),
            ContextHealth::Critical
        );
    }

    #[test]
    fn classify_context_health_treats_zero_budget_as_critical() {
        assert_eq!(classify_context_health(0, 0), ContextHealth::Critical);
        assert_eq!(classify_context_health(100, 0), ContextHealth::Critical);
    }

    #[test]
    fn auto_compact_threshold_matches_high_health_boundary() {
        // The "HIGH" status must mean compaction is actually triggering, so
        // the UI label cannot drift from the actual auto-compaction policy.
        let budget = active_input_budget(64_000, 16_384);
        let just_under = (budget * AUTO_COMPACT_PERCENT / 100).saturating_sub(1);
        let at_threshold = budget * AUTO_COMPACT_PERCENT / 100;

        assert!(!should_compact_request(
            just_under,
            64_000,
            16_384,
            AUTO_COMPACT_PERCENT
        ));
        assert!(should_compact_request(
            at_threshold,
            64_000,
            16_384,
            AUTO_COMPACT_PERCENT
        ));
        assert_eq!(
            classify_context_health(at_threshold, budget),
            ContextHealth::High
        );
    }
}
