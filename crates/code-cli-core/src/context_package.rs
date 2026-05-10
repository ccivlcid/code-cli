//! Runtime-aware context package estimation.
//!
//! This module answers one deliberately narrow question: "what does this
//! provider runtime actually send to the model for this turn?"  UI context
//! display and auto-compaction both depend on this answer, so the policy lives
//! here instead of being duplicated across engine/query modules.

use code_cli_provider::{ApiMessage, ImageTokenProfile, LlmProvider, ProviderRuntime};
use code_cli_tools::{ToolContext, ToolRegistry};

/// Runtime class used by context packaging decisions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ContextRuntime {
    #[default]
    NativeApi,
    CustomApi,
    WrapCliStateless,
}

/// Token estimate for the actual model-facing context package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextPackageEstimate {
    pub runtime: ContextRuntime,
    pub system_prompt_sent: bool,
    pub native_tools_sent: bool,
    pub overhead_tokens: usize,
    pub system_tokens: usize,
    pub message_tokens: usize,
    pub tool_tokens: usize,
    pub wrapper_tokens: usize,
    pub total_tokens: usize,
    pub active_budget_tokens: usize,
    pub context_window_tokens: u32,
    pub max_output_tokens: u32,
}

/// Inputs required to estimate one provider-bound context package.
pub struct ContextPackageInput<'a> {
    pub messages: &'a [ApiMessage],
    /// System prompt after caller-specific runtime-context enrichment.
    pub system_prompt: &'a str,
    pub provider: &'a dyn LlmProvider,
    pub registry: &'a ToolRegistry,
    pub model: &'a str,
    pub tool_ctx: &'a ToolContext,
}

#[derive(Debug, Clone, Copy)]
struct ContextPackagePolicy {
    runtime: ContextRuntime,
    include_system_prompt: bool,
    include_native_tools: bool,
    wrapper_tokens: usize,
}

/// Estimate the actual provider-facing context package for a turn.
pub fn estimate_context_package(input: ContextPackageInput<'_>) -> ContextPackageEstimate {
    let policy = context_package_policy(input.provider);
    let tools = if policy.include_native_tools {
        input
            .registry
            .tool_definitions_for(input.tool_ctx.allowed_tools.as_deref())
    } else {
        Vec::new()
    };
    let system_prompt = if policy.include_system_prompt {
        input.system_prompt
    } else {
        ""
    };
    let image_profile = ImageTokenProfile::for_provider(input.provider.name());
    let breakdown = crate::context_budget::estimate_completion_request_breakdown_with_profile(
        input.messages,
        system_prompt,
        &tools,
        image_profile,
    );
    let context_window = input.provider.context_window(input.model);
    let max_output = input.provider.max_output_tokens(input.model);
    let active_budget =
        crate::context_budget::active_input_budget(context_window, max_output).max(1);
    // For runtimes that flatten everything into one prompt string (WRAP CLI),
    // ask the provider for the actual packed-prompt token count. This catches
    // role labels in the flattened context, the prompt-frame text, and any
    // input-budget truncation — all of which the per-component breakdown
    // cannot see. API providers leave the hook at `None`, so the structured
    // sum stays the source of truth there.
    let packed_total = input.provider.estimate_packed_prompt_tokens(
        input.messages,
        input.system_prompt,
        input.model,
    );
    let total = packed_total.unwrap_or_else(|| {
        breakdown
            .total_tokens()
            .saturating_add(policy.wrapper_tokens)
    });

    ContextPackageEstimate {
        runtime: policy.runtime,
        system_prompt_sent: policy.include_system_prompt,
        native_tools_sent: policy.include_native_tools,
        overhead_tokens: breakdown.overhead_tokens,
        system_tokens: breakdown.system_tokens,
        message_tokens: breakdown.message_tokens,
        tool_tokens: breakdown.tool_tokens,
        wrapper_tokens: policy.wrapper_tokens,
        total_tokens: total,
        active_budget_tokens: active_budget,
        context_window_tokens: context_window,
        max_output_tokens: max_output,
    }
}

fn context_package_policy(provider: &dyn LlmProvider) -> ContextPackagePolicy {
    match provider.capabilities().runtime {
        ProviderRuntime::NativeApi => ContextPackagePolicy {
            runtime: ContextRuntime::NativeApi,
            include_system_prompt: true,
            include_native_tools: true,
            wrapper_tokens: 0,
        },
        ProviderRuntime::CustomApi => ContextPackagePolicy {
            runtime: ContextRuntime::CustomApi,
            include_system_prompt: true,
            include_native_tools: true,
            wrapper_tokens: 0,
        },
        ProviderRuntime::WrapCli => wrap_cli_policy(provider.name()),
    }
}

fn wrap_cli_policy(provider_name: &str) -> ContextPackagePolicy {
    ContextPackagePolicy {
        runtime: ContextRuntime::WrapCliStateless,
        // Gemini CLI injects its own coding-agent system prompt and native
        // tool schema. Other wrapped CLIs receive code-cli's system prompt as
        // text inside the flattened stdin/file prompt.
        include_system_prompt: provider_name != "gemini",
        include_native_tools: false,
        wrapper_tokens: wrap_cli_prompt_wrapper_tokens(provider_name),
    }
}

fn wrap_cli_prompt_wrapper_tokens(provider_name: &str) -> usize {
    let mut wrapper =
        String::from("Conversation context from this code-cli session:\n\nCurrent user request:\n");
    if provider_name != "gemini" {
        wrapper.push_str("[System: ]\n\n");
    }
    code_cli_provider::estimate_text_tokens(&wrapper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_provider::{CompletionRequest, ContentBlock, ProviderError, Role, StreamResult};
    use code_cli_tools::{PermissionMode, ToolRegistry};
    use std::path::PathBuf;

    struct EstimateProvider {
        name: &'static str,
        runtime: ProviderRuntime,
        packed_override: Option<usize>,
    }

    impl EstimateProvider {
        fn new(name: &'static str, runtime: ProviderRuntime) -> Self {
            Self {
                name,
                runtime,
                packed_override: None,
            }
        }

        fn with_packed(mut self, packed: usize) -> Self {
            self.packed_override = Some(packed);
            self
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for EstimateProvider {
        fn name(&self) -> &str {
            self.name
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

        fn capabilities(&self) -> code_cli_provider::ProviderCapabilities {
            match self.runtime {
                ProviderRuntime::NativeApi => {
                    code_cli_provider::ProviderCapabilities::native_api(self.name)
                }
                ProviderRuntime::CustomApi => code_cli_provider::ProviderCapabilities::custom_api(),
                ProviderRuntime::WrapCli => code_cli_provider::ProviderCapabilities::wrap_cli(),
            }
        }

        fn estimate_packed_prompt_tokens(
            &self,
            _messages: &[ApiMessage],
            _system_prompt: &str,
            _model: &str,
        ) -> Option<usize> {
            self.packed_override
        }
    }

    fn estimate_for(provider: &EstimateProvider) -> ContextPackageEstimate {
        let messages = vec![ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "hello".to_string(),
            }],
        }];
        let registry = ToolRegistry::new();
        let tool_ctx = ToolContext {
            cwd: PathBuf::from("C:/repo"),
            session_id: "session".to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };
        estimate_context_package(ContextPackageInput {
            messages: &messages,
            system_prompt: "system prompt",
            provider,
            registry: &registry,
            model: "test-model",
            tool_ctx: &tool_ctx,
        })
    }

    #[test]
    fn native_api_package_sends_system_and_native_tools() {
        let provider = EstimateProvider::new("openai", ProviderRuntime::NativeApi);

        let estimate = estimate_for(&provider);

        assert_eq!(estimate.runtime, ContextRuntime::NativeApi);
        assert!(estimate.system_prompt_sent);
        assert!(estimate.native_tools_sent);
        assert_eq!(estimate.wrapper_tokens, 0);
        assert!(estimate.total_tokens >= estimate.message_tokens);
    }

    #[test]
    fn wrap_cli_package_excludes_native_tools_but_keeps_non_gemini_system_prompt() {
        let provider = EstimateProvider::new("anthropic", ProviderRuntime::WrapCli);

        let estimate = estimate_for(&provider);

        assert_eq!(estimate.runtime, ContextRuntime::WrapCliStateless);
        assert!(estimate.system_prompt_sent);
        assert!(!estimate.native_tools_sent);
        assert!(estimate.wrapper_tokens > 0);
        assert_eq!(estimate.tool_tokens, 0);
    }

    #[test]
    fn gemini_wrap_cli_package_omits_system_prompt_and_native_tools() {
        let provider = EstimateProvider::new("gemini", ProviderRuntime::WrapCli);

        let estimate = estimate_for(&provider);

        assert_eq!(estimate.runtime, ContextRuntime::WrapCliStateless);
        assert!(!estimate.system_prompt_sent);
        assert!(!estimate.native_tools_sent);
        assert_eq!(estimate.system_tokens, 0);
        assert_eq!(estimate.tool_tokens, 0);
    }

    #[test]
    fn packed_estimate_overrides_structural_total_for_wrap_runtimes() {
        // The provider returns a fixed packed-prompt token count. The
        // package estimate must surface that value as `total_tokens` so the
        // health classifier and auto-compaction policy see what the child
        // process actually receives, not the structural sum that ignores
        // role labels and post-truncation length.
        let provider =
            EstimateProvider::new("anthropic", ProviderRuntime::WrapCli).with_packed(1_234);

        let estimate = estimate_for(&provider);

        assert_eq!(estimate.total_tokens, 1_234);
        // Per-component fields still report the structural decomposition so
        // the side-panel breakdown stays informative.
        assert!(estimate.message_tokens > 0);
    }

    #[test]
    fn packed_override_does_not_change_api_provider_total() {
        // API providers leave `estimate_packed_prompt_tokens` at `None`,
        // so even if a misconfigured override were attached, the structural
        // sum stays authoritative for native API runtimes.
        let provider = EstimateProvider::new("openai", ProviderRuntime::NativeApi);

        let estimate = estimate_for(&provider);
        let structural_sum = estimate
            .overhead_tokens
            .saturating_add(estimate.system_tokens)
            .saturating_add(estimate.message_tokens)
            .saturating_add(estimate.tool_tokens)
            .saturating_add(estimate.wrapper_tokens);

        assert_eq!(estimate.total_tokens, structural_sum);
    }
}
