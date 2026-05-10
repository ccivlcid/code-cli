use std::sync::Arc;

use code_cli_provider::{ApiMessage, CompletionRequest, LlmProvider};
use code_cli_tools::{ToolContext, ToolRegistry};

pub(super) fn build_completion_request(
    messages: &[ApiMessage],
    effective_system_prompt: &str,
    initial_tool_ctx: &ToolContext,
    tool_ctx: &ToolContext,
    provider: &Arc<dyn LlmProvider>,
    registry: &Arc<ToolRegistry>,
    model: &str,
) -> CompletionRequest {
    CompletionRequest {
        model: model.to_string(),
        messages: messages.to_vec(),
        system_prompt: system_prompt_with_runtime_context(
            effective_system_prompt,
            initial_tool_ctx,
            tool_ctx,
        ),
        tools: registry.tool_definitions_for(tool_ctx.allowed_tools.as_deref()),
        max_tokens: crate::context_budget::managed_max_output_tokens(
            provider.context_window(model),
            provider.max_output_tokens(model),
        ),
        temperature: None,
        permission_mode: tool_ctx.permission_mode.as_str().to_string(),
        cwd: Some(tool_ctx.cwd.clone()),
    }
}

pub(super) fn system_prompt_with_runtime_context(
    base: &str,
    initial: &ToolContext,
    current: &ToolContext,
) -> String {
    if initial.cwd == current.cwd && initial.permission_mode == current.permission_mode {
        return base.to_string();
    }

    format!(
        "{base}\n\n# Runtime Context Override\n\n- Current working directory: {}\n- Permission mode: {}\n",
        current.cwd.display(),
        current.permission_mode
    )
}
