//! Single source for context-pressure environment overrides.
//!
//! `CODE_CLI_CONTEXT_MODE`, `CODE_CLI_CONTEXT_CAP_TOKENS`, and
//! `CODE_CLI_MAX_OUTPUT_TOKENS` used to be parsed independently in
//! `code-cli-core::context_budget` (used by API providers + UI display +
//! auto-compaction) and in `code-cli-provider::cli` (used by WRAP CLI prompt
//! trimming). Two parsers means the two paths could disagree silently if
//! one was edited and the other wasn't. Both now call into this module.

/// Active input-token cap for "fast" mode — a small budget tuned to
/// optimize prompt-cache hits on long-context models.
pub const FAST_INPUT_TOKENS: usize = 32_000;
/// Active input-token cap for default mode.
pub const DEFAULT_INPUT_TOKENS: usize = 64_000;
/// Active input-token cap for "large" mode — power-user explicit opt-in.
pub const LARGE_INPUT_TOKENS: usize = 128_000;

/// Output-token cap for "fast" mode.
pub const FAST_OUTPUT_TOKENS: u32 = 8_192;
/// Output-token cap for default mode.
pub const DEFAULT_OUTPUT_TOKENS: u32 = 16_384;
/// Output-token cap for "large" mode.
pub const LARGE_OUTPUT_TOKENS: u32 = 32_768;

/// Resolve the active input-token cap from environment overrides.
///
/// Honors `CODE_CLI_CONTEXT_CAP_TOKENS` (explicit numeric override) first,
/// then `CODE_CLI_CONTEXT_MODE` (`fast` / `default` / `large` / `max`).
/// Returns `None` when neither is set so callers decide their own default:
/// native API providers prefer the conservative [`DEFAULT_INPUT_TOKENS`]
/// (code-cli is paying the bill, so cost discipline matters), while WRAP
/// CLI providers fall through to the model's actual native window so
/// code-cli does not silently truncate conversation that the underlying
/// CLI could comfortably hold.
pub fn active_input_cap_tokens() -> Option<usize> {
    if let Some(n) = env_usize("CODE_CLI_CONTEXT_CAP_TOKENS") {
        return Some(n);
    }
    match context_mode().as_deref() {
        Some("fast") => Some(FAST_INPUT_TOKENS),
        Some("default") => Some(DEFAULT_INPUT_TOKENS),
        Some("large") => Some(LARGE_INPUT_TOKENS),
        Some("max") => Some(usize::MAX),
        _ => None,
    }
}

/// Resolve the output-token cap from environment overrides.
pub fn output_cap_tokens() -> u32 {
    env_u32("CODE_CLI_MAX_OUTPUT_TOKENS").unwrap_or_else(|| match context_mode().as_deref() {
        Some("fast") => FAST_OUTPUT_TOKENS,
        Some("large") => LARGE_OUTPUT_TOKENS,
        Some("max") => u32::MAX,
        _ => DEFAULT_OUTPUT_TOKENS,
    })
}

fn context_mode() -> Option<String> {
    std::env::var("CODE_CLI_CONTEXT_MODE")
        .ok()
        .map(|mode| mode.trim().to_ascii_lowercase())
        .filter(|mode| !mode.is_empty())
}

fn env_usize(name: &str) -> Option<usize> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
}

fn env_u32(name: &str) -> Option<u32> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|value| *value > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_cap_constants_match_documented_modes() {
        const { assert!(FAST_INPUT_TOKENS < DEFAULT_INPUT_TOKENS) };
        const { assert!(DEFAULT_INPUT_TOKENS < LARGE_INPUT_TOKENS) };
    }

    #[test]
    fn output_cap_constants_match_documented_modes() {
        const { assert!(FAST_OUTPUT_TOKENS < DEFAULT_OUTPUT_TOKENS) };
        const { assert!(DEFAULT_OUTPUT_TOKENS < LARGE_OUTPUT_TOKENS) };
    }

    #[test]
    fn active_input_cap_tokens_returns_none_when_no_overrides() {
        // Env vars are process-wide. We restore prior values so neighboring
        // tests are not poisoned by our scratch state.
        let prev_cap = std::env::var("CODE_CLI_CONTEXT_CAP_TOKENS").ok();
        let prev_mode = std::env::var("CODE_CLI_CONTEXT_MODE").ok();
        // SAFETY: tests in this file are the only callers of these env
        // overrides; setting/unsetting here matches how Rust integration
        // tests handle env-based configuration.
        unsafe {
            std::env::remove_var("CODE_CLI_CONTEXT_CAP_TOKENS");
            std::env::remove_var("CODE_CLI_CONTEXT_MODE");
        }

        assert!(active_input_cap_tokens().is_none());

        unsafe {
            std::env::set_var("CODE_CLI_CONTEXT_MODE", "fast");
        }
        assert_eq!(active_input_cap_tokens(), Some(FAST_INPUT_TOKENS));

        // Restore the original env so the rest of the test binary sees what
        // it expects.
        unsafe {
            match prev_cap {
                Some(value) => std::env::set_var("CODE_CLI_CONTEXT_CAP_TOKENS", value),
                None => std::env::remove_var("CODE_CLI_CONTEXT_CAP_TOKENS"),
            }
            match prev_mode {
                Some(value) => std::env::set_var("CODE_CLI_CONTEXT_MODE", value),
                None => std::env::remove_var("CODE_CLI_CONTEXT_MODE"),
            }
        }
    }
}
