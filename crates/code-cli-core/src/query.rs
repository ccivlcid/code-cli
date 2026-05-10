use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use code_cli_provider::{ApiMessage, LlmProvider, RateLimitSnapshot, StopReason, TokenUsage};
use code_cli_tools::orchestration::run_tool_calls_with_permission;
use code_cli_tools::{ToolContext, ToolRegistry};
use serde::{Deserialize, Serialize};

use crate::verify::VerifyOutcome;

mod auto_compact;
mod hook_context;
mod message;
mod request;
mod stream;
mod tool_flow;

#[cfg(test)]
mod tests;

use auto_compact::{
    RequestBudgetContext, maybe_auto_compact, maybe_compact_near_context_limit,
    maybe_report_turn_progress,
};
use hook_context::build_effective_system_prompt;
use message::send_turn_complete;
use stream::{
    AssistantTurn, StreamOpenOutcome, StreamOpenParams, StreamOutcome, collect_assistant_turn,
    open_provider_stream,
};
use tool_flow::{
    TextOnlyAction, TextOnlyTurnContext, append_tool_results, apply_tool_only_turn_limit,
    filter_tool_calls_with_hooks, handle_cancelled_before_tools, handle_text_only_turn,
    push_assistant_message, run_post_tool_use_hooks, should_stop_after_tool_errors,
    update_tool_error_counters,
};

pub(crate) const MANAGED_CLI_EDITS_PERMISSION: &str = "Managed CLI edits";

pub(super) type EventTx = tokio::sync::mpsc::UnboundedSender<TurnEvent>;

#[derive(Debug, Clone)]
pub enum TurnEvent {
    TextDelta(String),
    ThinkingDelta(String),
    ToolStart {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        name: String,
        summary: String,
        content: String,
        is_error: bool,
    },
    ToolProgress(String),
    UsageUpdated(TokenUsage),
    TurnComplete {
        usage: TokenUsage,
        metrics: ResponseMetrics,
    },
    RateLimits(RateLimitSnapshot),
    VerifyOutcome {
        command: String,
        iteration: u32,
        max_iterations: u32,
        outcome: VerifyOutcome,
    },
    WorktreeChanged {
        paths: Vec<String>,
    },
    ToolContextUpdated(ToolContext),
    Error(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ResponseMetrics {
    pub provider: String,
    pub model: String,
    pub total_ms: u64,
    pub first_response_ms: Option<u64>,
    pub output_tokens_per_second: Option<f64>,
}

impl ResponseMetrics {
    pub fn from_parts(
        provider: impl Into<String>,
        model: impl Into<String>,
        total: Duration,
        first_response: Option<Duration>,
        output_tokens: u32,
    ) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            total_ms: duration_ms(total),
            first_response_ms: first_response.map(duration_ms),
            output_tokens_per_second: output_tokens_per_second(total, output_tokens),
        }
    }
}

pub(super) struct ResponseMetricsTracker {
    provider: String,
    model: String,
    started_at: Instant,
    first_response_at: Option<Instant>,
}

impl ResponseMetricsTracker {
    fn new(provider: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: model.into(),
            started_at: Instant::now(),
            first_response_at: None,
        }
    }

    pub(super) fn mark_first_response(&mut self) {
        if self.first_response_at.is_none() {
            self.first_response_at = Some(Instant::now());
        }
    }

    pub(super) fn snapshot(&self, usage: &TokenUsage) -> ResponseMetrics {
        let total = self.started_at.elapsed();
        let first = self.first_response_at.map(|seen| {
            seen.checked_duration_since(self.started_at)
                .unwrap_or_default()
        });
        ResponseMetrics::from_parts(
            self.provider.clone(),
            self.model.clone(),
            total,
            first,
            usage.output_tokens,
        )
    }
}

fn duration_ms(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

fn output_tokens_per_second(total: Duration, output_tokens: u32) -> Option<f64> {
    if output_tokens == 0 {
        return None;
    }
    let seconds = total.as_secs_f64();
    if seconds <= f64::EPSILON {
        return None;
    }
    Some(f64::from(output_tokens) / seconds)
}

struct TurnProgressReporter {
    event_tx: EventTx,
}

impl code_cli_tools::ToolProgress for TurnProgressReporter {
    fn report(&self, message: &str) {
        let _ = self
            .event_tx
            .send(TurnEvent::ToolProgress(message.to_string()));
    }
}

pub struct TurnParams<'a> {
    pub messages: &'a mut Vec<ApiMessage>,
    pub system_prompt: &'a str,
    pub provider: Arc<dyn LlmProvider>,
    pub registry: Arc<ToolRegistry>,
    pub tool_ctx: &'a ToolContext,
    pub model: &'a str,
    pub event_tx: EventTx,
    pub cancel: Arc<AtomicBool>,
    pub hooks: Arc<crate::hooks::HookManager>,
    pub permission_tx: Option<code_cli_tools::PermissionTx>,
    pub ask_user_tx: Option<code_cli_tools::AskUserTx>,
}

pub async fn run_turn_loop(params: TurnParams<'_>) -> anyhow::Result<()> {
    let TurnParams {
        messages,
        system_prompt,
        provider,
        registry,
        tool_ctx,
        model,
        event_tx,
        cancel,
        hooks,
        permission_tx,
        ask_user_tx,
    } = params;
    let initial_tool_ctx = context_snapshot_for_event(tool_ctx);
    let mut tool_ctx = tool_ctx.clone();
    tool_ctx.progress = Some(Arc::new(TurnProgressReporter {
        event_tx: event_tx.clone(),
    }));
    tool_ctx.ask_user_tx = ask_user_tx;
    let mut total_usage = TokenUsage::default();
    let mut max_tokens_retries = 0;
    let mut consecutive_errors = 0u32;
    let mut total_tool_errors = 0u32;
    let mut consecutive_tool_only_turns = 0u32;
    let mut prompt_too_long_retries = 0u32;
    let max_turns = 50;
    let mut metrics = ResponseMetricsTracker::new(provider.name(), model);

    let effective_system_prompt =
        build_effective_system_prompt(system_prompt, messages, &hooks, &tool_ctx, &event_tx).await;

    for turn in 0..max_turns {
        maybe_report_turn_progress(turn, max_turns, &event_tx);
        let budget_ctx = RequestBudgetContext {
            effective_system_prompt: &effective_system_prompt,
            initial_tool_ctx: &initial_tool_ctx,
            provider: &provider,
            registry: &registry,
            model,
            tool_ctx: &tool_ctx,
            event_tx: &event_tx,
        };
        maybe_auto_compact(messages, &hooks, &budget_ctx).await;

        hooks
            .fire(
                crate::hooks::HookEvent::PreMessage,
                &crate::hooks::HookContext {
                    session_id: Some(tool_ctx.session_id.clone()),
                    cwd: Some(tool_ctx.cwd.display().to_string()),
                    ..Default::default()
                },
            )
            .await;

        let budget_ctx = RequestBudgetContext {
            effective_system_prompt: &effective_system_prompt,
            initial_tool_ctx: &initial_tool_ctx,
            provider: &provider,
            registry: &registry,
            model,
            tool_ctx: &tool_ctx,
            event_tx: &event_tx,
        };
        maybe_compact_near_context_limit(messages, &budget_ctx).await;

        let stream = match open_provider_stream(StreamOpenParams {
            messages,
            effective_system_prompt: &effective_system_prompt,
            initial_tool_ctx: &initial_tool_ctx,
            tool_ctx: &mut tool_ctx,
            provider: &provider,
            registry: &registry,
            model,
            prompt_too_long_retries: &mut prompt_too_long_retries,
            event_tx: &event_tx,
            permission_tx: permission_tx.as_ref(),
            total_usage: &total_usage,
        })
        .await?
        {
            StreamOpenOutcome::Ready(stream) => stream,
            StreamOpenOutcome::Completed => return Ok(()),
        };
        let AssistantTurn {
            assistant_text,
            mut tool_calls,
            stop_reason: current_stop_reason,
        } = match collect_assistant_turn(stream, &cancel, &event_tx, &mut total_usage, &mut metrics)
            .await?
        {
            StreamOutcome::Completed(turn) => turn,
            StreamOutcome::Cancelled => {
                send_turn_complete(&event_tx, &total_usage, metrics.snapshot(&total_usage));
                return Ok(());
            }
        };

        hooks
            .fire(
                crate::hooks::HookEvent::PostMessage,
                &crate::hooks::HookContext {
                    session_id: Some(tool_ctx.session_id.clone()),
                    cwd: Some(tool_ctx.cwd.display().to_string()),
                    ..Default::default()
                },
            )
            .await;

        if current_stop_reason == StopReason::MaxTokens && !tool_calls.is_empty() {
            let _ = event_tx.send(TurnEvent::Error(
                "Max tokens reached while building a tool call. Asking the model to resume."
                    .to_string(),
            ));
            tool_calls.clear();
        }
        push_assistant_message(messages, assistant_text, &tool_calls);

        if provider.is_managed_agent() {
            send_turn_complete(&event_tx, &total_usage, metrics.snapshot(&total_usage));
            return Ok(());
        }

        if tool_calls.is_empty() {
            consecutive_tool_only_turns = 0;
            if handle_text_only_turn(
                messages,
                current_stop_reason,
                &mut max_tokens_retries,
                TextOnlyTurnContext {
                    hooks: &hooks,
                    tool_ctx: &tool_ctx,
                    event_tx: &event_tx,
                    total_usage: &total_usage,
                    metrics: &metrics,
                },
            )
            .await
                == TextOnlyAction::Continue
            {
                continue;
            }
            return Ok(());
        }

        apply_tool_only_turn_limit(messages, &mut consecutive_tool_only_turns, &event_tx);

        if handle_cancelled_before_tools(
            messages,
            &tool_calls,
            &cancel,
            &event_tx,
            &total_usage,
            &metrics,
        ) {
            return Ok(());
        }

        let (allowed_calls, blocked_results) =
            filter_tool_calls_with_hooks(tool_calls, &hooks, &tool_ctx, &event_tx).await;

        let mut results = run_tool_calls_with_permission(
            allowed_calls,
            &registry,
            &mut tool_ctx,
            permission_tx.as_ref(),
        )
        .await;
        results.extend(blocked_results);

        if results.iter().any(|r| r.result.context_update.is_some()) {
            let _ = event_tx.send(TurnEvent::ToolContextUpdated(context_snapshot_for_event(
                &tool_ctx,
            )));
        }

        let should_prevent = run_post_tool_use_hooks(&results, &hooks, &tool_ctx, &event_tx).await;
        let all_errors = append_tool_results(messages, &results, &event_tx);

        if should_prevent {
            send_turn_complete(&event_tx, &total_usage, metrics.snapshot(&total_usage));
            return Ok(());
        }

        update_tool_error_counters(all_errors, &mut consecutive_errors, &mut total_tool_errors);
        if should_stop_after_tool_errors(consecutive_errors, total_tool_errors, &event_tx) {
            send_turn_complete(&event_tx, &total_usage, metrics.snapshot(&total_usage));
            return Ok(());
        }
    }

    let _ = event_tx.send(TurnEvent::Error(format!(
        "Max turns ({}) reached. Use /compact to reduce context or continue with a new message.",
        max_turns
    )));
    send_turn_complete(&event_tx, &total_usage, metrics.snapshot(&total_usage));
    Ok(())
}

fn context_snapshot_for_event(ctx: &ToolContext) -> ToolContext {
    let mut snapshot = ctx.clone();
    snapshot.progress = None;
    snapshot.permission_tx = None;
    snapshot.ask_user_tx = None;
    snapshot
}
