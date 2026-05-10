use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use code_cli_provider::{
    ApiMessage, LlmProvider, ProviderError, StopReason, StreamEvent, StreamResult, TokenUsage,
};
use code_cli_tools::orchestration::ToolCall;
use code_cli_tools::{
    PermissionAnswer, PermissionMode, PermissionPayload, PermissionPrompt, PermissionTx,
    ToolContext, ToolRegistry,
};
use futures::StreamExt;

use super::auto_compact::compact_messages_in_place;
use super::message::{send_status, send_turn_complete};
use super::request::build_completion_request;
use super::{
    EventTx, MANAGED_CLI_EDITS_PERMISSION, ResponseMetrics, ResponseMetricsTracker, TurnEvent,
};

pub(super) struct AssistantTurn {
    pub(super) assistant_text: String,
    pub(super) tool_calls: Vec<ToolCall>,
    pub(super) stop_reason: StopReason,
}

impl AssistantTurn {
    fn new() -> Self {
        Self {
            assistant_text: String::new(),
            tool_calls: Vec::new(),
            stop_reason: StopReason::EndTurn,
        }
    }
}

pub(super) enum StreamOutcome {
    Completed(AssistantTurn),
    Cancelled,
}

pub(super) enum StreamOpenOutcome {
    Ready(StreamResult),
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetryAction {
    Retry,
    Complete,
}

pub(super) struct StreamOpenParams<'a> {
    pub(super) messages: &'a mut Vec<ApiMessage>,
    pub(super) effective_system_prompt: &'a str,
    pub(super) initial_tool_ctx: &'a ToolContext,
    pub(super) tool_ctx: &'a mut ToolContext,
    pub(super) provider: &'a Arc<dyn LlmProvider>,
    pub(super) registry: &'a Arc<ToolRegistry>,
    pub(super) model: &'a str,
    pub(super) prompt_too_long_retries: &'a mut u32,
    pub(super) event_tx: &'a EventTx,
    pub(super) permission_tx: Option<&'a PermissionTx>,
    pub(super) total_usage: &'a TokenUsage,
}

pub(super) async fn open_provider_stream(
    params: StreamOpenParams<'_>,
) -> anyhow::Result<StreamOpenOutcome> {
    let mut params = params;
    if let Some(outcome) = apply_managed_cli_permission_preflight(&mut params).await {
        return Ok(outcome);
    }
    let mut rate_limit_retries = 0u32;

    loop {
        match request_provider_stream(&params).await {
            Ok(stream) => return Ok(StreamOpenOutcome::Ready(stream)),
            Err(error) => {
                let action =
                    handle_stream_open_error(error, &mut params, &mut rate_limit_retries).await?;
                if action == RetryAction::Complete {
                    return Ok(StreamOpenOutcome::Completed);
                }
            }
        }
    }
}

async fn apply_managed_cli_permission_preflight(
    params: &mut StreamOpenParams<'_>,
) -> Option<StreamOpenOutcome> {
    if !params.provider.is_managed_agent() {
        return None;
    }

    match params.tool_ctx.permission_mode {
        PermissionMode::Bypass | PermissionMode::AcceptEdits => {
            params.tool_ctx.permission_mode = PermissionMode::Bypass;
            None
        }
        PermissionMode::Plan | PermissionMode::Default => {
            default_managed_cli_permission_preflight(params).await
        }
    }
}

async fn default_managed_cli_permission_preflight(
    params: &mut StreamOpenParams<'_>,
) -> Option<StreamOpenOutcome> {
    if params
        .tool_ctx
        .session_allowed
        .iter()
        .any(|tool| tool == MANAGED_CLI_EDITS_PERMISSION)
    {
        params.tool_ctx.permission_mode = PermissionMode::Bypass;
        return None;
    }

    let Some(permission_tx) = params.permission_tx else {
        return Some(stop_managed_cli_without_starting(
            params,
            "Managed CLI provider was not started because no permission UI is available.",
        ));
    };

    match ask_managed_cli_edit_permission(permission_tx, params).await {
        PermissionAnswer::Allow => {
            params.tool_ctx.permission_mode = PermissionMode::Bypass;
            None
        }
        PermissionAnswer::AlwaysAllow => {
            if !params
                .tool_ctx
                .session_allowed
                .iter()
                .any(|tool| tool == MANAGED_CLI_EDITS_PERMISSION)
            {
                params
                    .tool_ctx
                    .session_allowed
                    .push(MANAGED_CLI_EDITS_PERMISSION.to_string());
            }
            params.tool_ctx.permission_mode = PermissionMode::Bypass;
            let _ = params
                .event_tx
                .send(TurnEvent::ToolContextUpdated(params.tool_ctx.clone()));
            None
        }
        PermissionAnswer::Deny => Some(stop_managed_cli_without_starting(
            params,
            "Managed CLI provider was not started because permission was denied.",
        )),
    }
}

async fn ask_managed_cli_edit_permission(
    permission_tx: &PermissionTx,
    params: &StreamOpenParams<'_>,
) -> PermissionAnswer {
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    let prompt = PermissionPrompt {
        tool_name: MANAGED_CLI_EDITS_PERMISSION.to_string(),
        description: "Allow WRAP mode external CLI to run this turn?".to_string(),
        input_summary: format!(
            "Provider: {}\nRuntime: WRAP mode\nWorking directory: {}\n\nExternal CLI owns its internal tools. code-cli preflights this turn and shows parsed telemetry; native per-tool permissions, hooks, and MCP do not wrap internal CLI actions.\n\nChild CLI prompts are disabled so code-cli remains the outer approval gate.",
            params.provider.name(),
            params.tool_ctx.cwd.display()
        ),
        payload: PermissionPayload::None,
        response_tx,
    };

    if permission_tx.send(prompt).is_err() {
        return PermissionAnswer::Deny;
    }

    response_rx.await.unwrap_or(PermissionAnswer::Deny)
}

fn stop_managed_cli_without_starting(
    params: &StreamOpenParams<'_>,
    message: &'static str,
) -> StreamOpenOutcome {
    send_status(params.event_tx, message);
    send_turn_complete(
        params.event_tx,
        params.total_usage,
        ResponseMetrics::from_parts(
            params.provider.name(),
            params.model,
            Duration::ZERO,
            None,
            params.total_usage.output_tokens,
        ),
    );
    StreamOpenOutcome::Completed
}

async fn request_provider_stream(
    params: &StreamOpenParams<'_>,
) -> Result<StreamResult, ProviderError> {
    let request = build_completion_request(
        params.messages.as_slice(),
        params.effective_system_prompt,
        params.initial_tool_ctx,
        params.tool_ctx,
        params.provider,
        params.registry,
        params.model,
    );
    params.provider.stream_completion(request).await
}

async fn handle_stream_open_error(
    error: ProviderError,
    params: &mut StreamOpenParams<'_>,
    rate_limit_retries: &mut u32,
) -> anyhow::Result<RetryAction> {
    match error {
        ProviderError::RateLimit { retry_after_ms } => {
            wait_after_rate_limit(retry_after_ms, rate_limit_retries, params.event_tx).await?;
            Ok(RetryAction::Retry)
        }
        ProviderError::PromptTooLong => Ok(recover_from_prompt_too_long(params).await),
        e => Err(e.into()),
    }
}

async fn wait_after_rate_limit(
    retry_after_ms: u64,
    retries: &mut u32,
    event_tx: &EventTx,
) -> anyhow::Result<()> {
    *retries += 1;
    if *retries > 3 {
        send_status(event_tx, "Rate limited after 3 retries. Try again later.");
        return Err(anyhow::anyhow!("Rate limited after 3 retries"));
    }

    let wait = retry_after_ms.min(30_000);
    send_status(
        event_tx,
        format!(
            "Rate limited. Retrying in {}s... ({}/3)",
            wait / 1000,
            *retries
        ),
    );
    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
    Ok(())
}

async fn recover_from_prompt_too_long(params: &mut StreamOpenParams<'_>) -> RetryAction {
    *params.prompt_too_long_retries += 1;
    let pre = current_package_estimate(params);
    if *params.prompt_too_long_retries > 2 {
        send_status(
            params.event_tx,
            format!(
                "Prompt too long after 2 compaction attempts ({} / {} tokens). Use /compact manually.",
                pre.total_tokens, pre.active_budget_tokens
            ),
        );
        complete_recovery(params);
        return RetryAction::Complete;
    }

    send_status(
        params.event_tx,
        format!(
            "[Prompt too long: {} / {} tokens. Auto-compacting...]",
            pre.total_tokens, pre.active_budget_tokens
        ),
    );
    let compacted = compact_messages_in_place(
        params.messages,
        params.provider,
        params.model,
        2,
        params.event_tx,
    )
    .await;
    if !compacted {
        complete_recovery(params);
        return RetryAction::Complete;
    }

    let post = current_package_estimate(params);
    let label = if post.total_tokens < pre.total_tokens {
        "after compaction"
    } else {
        // Usually means the latest user message itself dominates the
        // prompt. We still retry — the retry counter bounds the loop —
        // but surface the situation so the user understands a second
        // PromptTooLong is likely on the way.
        "compaction did not measurably shrink prompt"
    };
    send_status(
        params.event_tx,
        format!(
            "[{label}: {} / {} tokens]",
            post.total_tokens, post.active_budget_tokens
        ),
    );
    RetryAction::Retry
}

fn current_package_estimate(
    params: &StreamOpenParams<'_>,
) -> crate::context_package::ContextPackageEstimate {
    let system_prompt = super::request::system_prompt_with_runtime_context(
        params.effective_system_prompt,
        params.initial_tool_ctx,
        params.tool_ctx,
    );
    crate::context_package::estimate_context_package(crate::context_package::ContextPackageInput {
        messages: params.messages,
        system_prompt: &system_prompt,
        provider: params.provider.as_ref(),
        registry: params.registry.as_ref(),
        model: params.model,
        tool_ctx: params.tool_ctx,
    })
}

fn complete_recovery(params: &StreamOpenParams<'_>) {
    send_turn_complete(
        params.event_tx,
        params.total_usage,
        ResponseMetrics::from_parts(
            params.provider.name(),
            params.model,
            Duration::ZERO,
            None,
            params.total_usage.output_tokens,
        ),
    );
}

pub(super) async fn collect_assistant_turn(
    mut stream: StreamResult,
    cancel: &AtomicBool,
    event_tx: &EventTx,
    total_usage: &mut TokenUsage,
    metrics: &mut ResponseMetricsTracker,
) -> anyhow::Result<StreamOutcome> {
    let mut turn = AssistantTurn::new();

    while let Some(event) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            send_status(event_tx, "Interrupted by user.");
            return Ok(StreamOutcome::Cancelled);
        }
        apply_stream_event(event, &mut turn, total_usage, event_tx, metrics)?;
    }

    Ok(StreamOutcome::Completed(turn))
}

fn apply_stream_event(
    event: Result<StreamEvent, ProviderError>,
    turn: &mut AssistantTurn,
    total_usage: &mut TokenUsage,
    event_tx: &EventTx,
    metrics: &mut ResponseMetricsTracker,
) -> anyhow::Result<()> {
    let event = match event {
        Ok(event) => event,
        Err(e) => {
            let _ = event_tx.send(TurnEvent::Error(e.to_string()));
            return Err(e.into());
        }
    };
    apply_success_stream_event(event, turn, total_usage, event_tx, metrics);
    Ok(())
}

fn apply_success_stream_event(
    event: StreamEvent,
    turn: &mut AssistantTurn,
    total_usage: &mut TokenUsage,
    event_tx: &EventTx,
    metrics: &mut ResponseMetricsTracker,
) {
    match event {
        StreamEvent::TextDelta { text } => {
            if !text.is_empty() {
                metrics.mark_first_response();
            }
            turn.assistant_text.push_str(&text);
            let _ = event_tx.send(TurnEvent::TextDelta(text));
        }
        StreamEvent::ThinkingDelta { text } => {
            let _ = event_tx.send(TurnEvent::ThinkingDelta(text));
        }
        StreamEvent::ToolUseComplete { id, name, input } => {
            metrics.mark_first_response();
            let _ = event_tx.send(TurnEvent::ToolStart {
                id: id.clone(),
                name: name.clone(),
                input: input.clone(),
            });
            turn.tool_calls.push(ToolCall {
                id,
                name,
                input,
                pre_approved: false,
            });
        }
        StreamEvent::ExternalToolStart { id, name, input } => {
            metrics.mark_first_response();
            let _ = event_tx.send(TurnEvent::ToolStart { id, name, input });
        }
        StreamEvent::ExternalToolResult {
            id,
            name,
            summary,
            content,
            is_error,
        } => {
            let _ = event_tx.send(TurnEvent::ToolResult {
                tool_use_id: id,
                name,
                summary,
                content,
                is_error,
            });
        }
        StreamEvent::Usage(usage) => {
            *total_usage = usage;
            let _ = event_tx.send(TurnEvent::UsageUpdated(total_usage.clone()));
        }
        StreamEvent::RateLimits(rate_limits) => {
            let _ = event_tx.send(TurnEvent::RateLimits(rate_limits));
        }
        StreamEvent::MessageStop {
            stop_reason: reason,
        } => {
            turn.stop_reason = reason;
        }
        StreamEvent::Error(msg) => {
            let _ = event_tx.send(TurnEvent::Error(msg));
        }
        _ => {}
    }
}
