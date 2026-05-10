use std::sync::atomic::{AtomicBool, Ordering};

use code_cli_provider::{ApiMessage, ContentBlock, Role, StopReason, TokenUsage};
use code_cli_tools::ToolContext;
use code_cli_tools::orchestration::{ToolCall, ToolCallResult};

use super::hook_context::report_hook_stderr;
use super::message::{send_status, send_turn_complete, text_message};
use super::{EventTx, ResponseMetricsTracker, TurnEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextOnlyAction {
    Complete,
    Continue,
}

pub(super) struct TextOnlyTurnContext<'a> {
    pub hooks: &'a crate::hooks::HookManager,
    pub tool_ctx: &'a ToolContext,
    pub event_tx: &'a EventTx,
    pub total_usage: &'a TokenUsage,
    pub metrics: &'a ResponseMetricsTracker,
}

pub(super) fn push_assistant_message(
    messages: &mut Vec<ApiMessage>,
    assistant_text: String,
    tool_calls: &[ToolCall],
) {
    let mut content_blocks = Vec::new();
    if !assistant_text.is_empty() {
        content_blocks.push(ContentBlock::Text {
            text: assistant_text,
        });
    }
    for tc in tool_calls {
        content_blocks.push(ContentBlock::ToolUse {
            id: tc.id.clone(),
            name: tc.name.clone(),
            input: tc.input.clone(),
        });
    }
    if content_blocks.is_empty() {
        return;
    }
    messages.push(ApiMessage {
        role: Role::Assistant,
        content: content_blocks,
    });
}

pub(super) async fn handle_text_only_turn(
    messages: &mut Vec<ApiMessage>,
    stop_reason: StopReason,
    max_tokens_retries: &mut u32,
    ctx: TextOnlyTurnContext<'_>,
) -> TextOnlyAction {
    let hook_ctx = crate::hooks::HookContext {
        session_id: Some(ctx.tool_ctx.session_id.clone()),
        cwd: Some(ctx.tool_ctx.cwd.display().to_string()),
        ..Default::default()
    };
    if ctx.hooks.fire_stop_hooks(&hook_ctx).await {
        send_turn_complete(
            ctx.event_tx,
            ctx.total_usage,
            ctx.metrics.snapshot(ctx.total_usage),
        );
        return TextOnlyAction::Complete;
    }

    if stop_reason != StopReason::MaxTokens {
        send_turn_complete(
            ctx.event_tx,
            ctx.total_usage,
            ctx.metrics.snapshot(ctx.total_usage),
        );
        return TextOnlyAction::Complete;
    }

    *max_tokens_retries += 1;
    if *max_tokens_retries > 3 {
        send_turn_complete(
            ctx.event_tx,
            ctx.total_usage,
            ctx.metrics.snapshot(ctx.total_usage),
        );
        return TextOnlyAction::Complete;
    }
    messages.push(text_message(
        Role::User,
        include_str!("../../prompts/max-tokens-recovery.md"),
    ));
    TextOnlyAction::Continue
}

pub(super) fn apply_tool_only_turn_limit(
    messages: &mut Vec<ApiMessage>,
    consecutive_tool_only_turns: &mut u32,
    event_tx: &EventTx,
) {
    *consecutive_tool_only_turns += 1;
    if *consecutive_tool_only_turns == 10 {
        messages.push(text_message(
            Role::User,
            include_str!("../../prompts/tool-turn-nudge.md"),
        ));
    } else if *consecutive_tool_only_turns >= 20 {
        send_status(event_tx, "[20 consecutive tool calls. Wrapping up.]");
        messages.push(text_message(
            Role::User,
            include_str!("../../prompts/tool-turn-stop.md"),
        ));
        *consecutive_tool_only_turns = 0;
    }
}

pub(super) fn handle_cancelled_before_tools(
    messages: &mut Vec<ApiMessage>,
    tool_calls: &[ToolCall],
    cancel: &AtomicBool,
    event_tx: &EventTx,
    total_usage: &TokenUsage,
    metrics: &ResponseMetricsTracker,
) -> bool {
    if !cancel.load(Ordering::Relaxed) {
        return false;
    }
    send_status(event_tx, "Interrupted by user.");
    append_cancelled_tool_results(messages, tool_calls, event_tx);
    send_turn_complete(event_tx, total_usage, metrics.snapshot(total_usage));
    true
}

fn append_cancelled_tool_results(
    messages: &mut Vec<ApiMessage>,
    tool_calls: &[ToolCall],
    event_tx: &EventTx,
) {
    if tool_calls.is_empty() {
        return;
    }
    let results: Vec<ToolCallResult> = tool_calls
        .iter()
        .map(|tc| ToolCallResult {
            tool_use_id: tc.id.clone(),
            tool_name: tc.name.clone(),
            result: code_cli_tools::ToolResult::error("Tool execution cancelled by user."),
        })
        .collect();
    append_tool_results(messages, &results, event_tx);
}

pub(super) async fn filter_tool_calls_with_hooks(
    tool_calls: Vec<ToolCall>,
    hooks: &crate::hooks::HookManager,
    tool_ctx: &ToolContext,
    event_tx: &EventTx,
) -> (Vec<ToolCall>, Vec<ToolCallResult>) {
    let mut allowed_calls = Vec::with_capacity(tool_calls.len());
    let mut blocked_results = Vec::new();
    for mut tc in tool_calls {
        let (hook_results, prevent) = pre_tool_use_hook(&tc, hooks, tool_ctx, event_tx).await;
        if prevent {
            blocked_results.push(blocked_tool_result(tc, &hook_results, event_tx));
        } else {
            if hook_results.iter().any(|result| {
                result
                    .response
                    .as_ref()
                    .is_some_and(crate::hooks::HookResponse::approves)
            }) {
                tc.pre_approved = true;
            }
            allowed_calls.push(tc);
        }
    }
    (allowed_calls, blocked_results)
}

async fn pre_tool_use_hook(
    tc: &ToolCall,
    hooks: &crate::hooks::HookManager,
    tool_ctx: &ToolContext,
    event_tx: &EventTx,
) -> (Vec<crate::hooks::HookResult>, bool) {
    let (hook_results, prevent) = hooks
        .fire_check_continuation(
            crate::hooks::HookEvent::PreToolUse,
            &crate::hooks::HookContext {
                tool_name: Some(tc.name.clone()),
                tool_input: Some(tc.input.clone()),
                session_id: Some(tool_ctx.session_id.clone()),
                cwd: Some(tool_ctx.cwd.display().to_string()),
                ..Default::default()
            },
        )
        .await;
    for result in &hook_results {
        report_hook_stderr(result.stderr.trim(), event_tx);
    }
    (hook_results, prevent)
}

fn blocked_tool_result(
    tc: ToolCall,
    hook_results: &[crate::hooks::HookResult],
    event_tx: &EventTx,
) -> ToolCallResult {
    let reason = hook_results
        .iter()
        .find_map(|r| r.response.as_ref().and_then(|resp| resp.reason.clone()))
        .unwrap_or_else(|| "blocked by PreToolUse hook".to_string());
    send_status(
        event_tx,
        format!("[Hook blocked tool {}: {}]", tc.name, reason),
    );
    ToolCallResult {
        tool_use_id: tc.id,
        tool_name: tc.name,
        result: code_cli_tools::ToolResult {
            output: code_cli_tools::ToolOutput::Error(format!("Blocked by hook: {}", reason)),
            context_update: None,
        },
    }
}

pub(super) async fn run_post_tool_use_hooks(
    results: &[ToolCallResult],
    hooks: &crate::hooks::HookManager,
    tool_ctx: &ToolContext,
    _event_tx: &EventTx,
) -> bool {
    let mut should_prevent = false;
    for ToolCallResult {
        tool_name, result, ..
    } in results
    {
        let (_, prevent) = hooks
            .fire_check_continuation(
                crate::hooks::HookEvent::PostToolUse,
                &crate::hooks::HookContext {
                    tool_name: Some(tool_name.clone()),
                    tool_response: Some(serde_json::Value::String(result.summary())),
                    session_id: Some(tool_ctx.session_id.clone()),
                    cwd: Some(tool_ctx.cwd.display().to_string()),
                    ..Default::default()
                },
            )
            .await;
        should_prevent |= prevent;
    }
    should_prevent
}

pub(super) fn append_tool_results(
    messages: &mut Vec<ApiMessage>,
    results: &[ToolCallResult],
    event_tx: &EventTx,
) -> bool {
    let mut tool_result_blocks = Vec::new();
    let mut all_errors = true;
    for ToolCallResult {
        tool_use_id,
        tool_name,
        result,
    } in results
    {
        let is_error = result.is_error();
        all_errors &= is_error;
        let summary = result.summary();
        let content = result.content().to_string();
        let _ = event_tx.send(TurnEvent::ToolResult {
            tool_use_id: tool_use_id.clone(),
            name: tool_name.clone(),
            summary,
            content: content.clone(),
            is_error,
        });
        tool_result_blocks.push(ContentBlock::ToolResult {
            tool_use_id: tool_use_id.clone(),
            content,
            is_error,
        });
    }
    messages.push(ApiMessage {
        role: Role::User,
        content: tool_result_blocks,
    });
    all_errors
}

pub(super) fn update_tool_error_counters(
    all_errors: bool,
    consecutive_errors: &mut u32,
    total_tool_errors: &mut u32,
) {
    if all_errors {
        *consecutive_errors += 1;
        *total_tool_errors += 1;
    } else {
        *consecutive_errors = 0;
    }
}

pub(super) fn should_stop_after_tool_errors(
    consecutive_errors: u32,
    total_tool_errors: u32,
    event_tx: &EventTx,
) -> bool {
    if consecutive_errors < 3 && total_tool_errors < 5 {
        return false;
    }
    send_status(
        event_tx,
        format!(
            "Stopping: {} consecutive errors, {} total. Please check the issue and try again.",
            consecutive_errors, total_tool_errors
        ),
    );
    true
}
