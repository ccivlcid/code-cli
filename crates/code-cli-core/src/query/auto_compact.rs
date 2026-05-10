use std::sync::Arc;

use code_cli_provider::{ApiMessage, LlmProvider};
use code_cli_tools::{ToolContext, ToolRegistry};

use crate::compaction::AUTO_COMPACT_KEEP_RECENT;

use super::EventTx;
use super::message::send_status;
use super::request::system_prompt_with_runtime_context;

pub(super) struct RequestBudgetContext<'a> {
    pub(super) effective_system_prompt: &'a str,
    pub(super) initial_tool_ctx: &'a ToolContext,
    pub(super) provider: &'a Arc<dyn LlmProvider>,
    pub(super) registry: &'a Arc<ToolRegistry>,
    pub(super) model: &'a str,
    pub(super) tool_ctx: &'a ToolContext,
    pub(super) event_tx: &'a EventTx,
}

pub(super) fn maybe_report_turn_progress(turn: usize, max_turns: usize, event_tx: &EventTx) {
    if turn > 0 && turn.is_multiple_of(5) {
        send_status(event_tx, format!("[Turn {}/{}]", turn + 1, max_turns));
    }
}

pub(super) async fn maybe_auto_compact(
    messages: &mut Vec<ApiMessage>,
    hooks: &crate::hooks::HookManager,
    ctx: &RequestBudgetContext<'_>,
) {
    let package = estimate_current_package(messages, ctx);
    if !crate::context_budget::should_compact_request(
        package.total_tokens,
        package.context_window_tokens,
        package.max_output_tokens,
        crate::context_budget::AUTO_COMPACT_PERCENT,
    ) {
        return;
    }

    let (_, prevent_compact) = hooks
        .fire_check_continuation(
            crate::hooks::HookEvent::PreCompact,
            &crate::hooks::HookContext {
                session_id: Some(ctx.tool_ctx.session_id.clone()),
                cwd: Some(ctx.tool_ctx.cwd.display().to_string()),
                ..Default::default()
            },
        )
        .await;
    if prevent_compact {
        send_status(
            ctx.event_tx,
            "[PreCompact hook vetoed automatic compaction]",
        );
        return;
    }

    send_status(ctx.event_tx, "[Compacting conversation...]");
    compact_messages_in_place(
        messages,
        ctx.provider,
        ctx.model,
        AUTO_COMPACT_KEEP_RECENT,
        ctx.event_tx,
    )
    .await;
}

pub(super) async fn maybe_compact_near_context_limit(
    messages: &mut Vec<ApiMessage>,
    ctx: &RequestBudgetContext<'_>,
) {
    let package = estimate_current_package(messages, ctx);
    if !crate::context_budget::should_compact_request(
        package.total_tokens,
        package.context_window_tokens,
        package.max_output_tokens,
        crate::context_budget::HARD_COMPACT_PERCENT,
    ) {
        return;
    }

    send_status(
        ctx.event_tx,
        "[Token budget: approaching limit, compacting...]",
    );
    compact_messages_in_place(
        messages,
        ctx.provider,
        ctx.model,
        AUTO_COMPACT_KEEP_RECENT,
        ctx.event_tx,
    )
    .await;
}

pub(super) async fn compact_messages_in_place(
    messages: &mut Vec<ApiMessage>,
    provider: &Arc<dyn LlmProvider>,
    model: &str,
    keep_recent: usize,
    event_tx: &EventTx,
) -> bool {
    match crate::compaction::compact_messages(messages, provider, model, keep_recent).await {
        Ok(compacted) => {
            let saved = crate::compaction::estimate_tokens(messages)
                .saturating_sub(crate::compaction::estimate_tokens(&compacted));
            *messages = compacted;
            send_status(event_tx, format!("[Compacted: ~{} tokens saved]", saved));
            true
        }
        Err(e) => {
            send_status(event_tx, format!("[Compaction failed: {}]", e));
            false
        }
    }
}

fn estimate_current_package(
    messages: &[ApiMessage],
    ctx: &RequestBudgetContext<'_>,
) -> crate::context_package::ContextPackageEstimate {
    let system_prompt = system_prompt_with_runtime_context(
        ctx.effective_system_prompt,
        ctx.initial_tool_ctx,
        ctx.tool_ctx,
    );
    crate::context_package::estimate_context_package(crate::context_package::ContextPackageInput {
        messages,
        system_prompt: &system_prompt,
        provider: ctx.provider.as_ref(),
        registry: ctx.registry.as_ref(),
        model: ctx.model,
        tool_ctx: ctx.tool_ctx,
    })
}
