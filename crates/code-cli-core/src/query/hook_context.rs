use code_cli_provider::{ApiMessage, ContentBlock, Role};
use code_cli_tools::ToolContext;

use super::EventTx;
use super::message::send_status;

pub(super) async fn build_effective_system_prompt(
    base: &str,
    messages: &[ApiMessage],
    hooks: &crate::hooks::HookManager,
    tool_ctx: &ToolContext,
    event_tx: &EventTx,
) -> String {
    let mut effective = base.to_string();
    let Some(prompt_text) = latest_user_text(messages) else {
        return effective;
    };

    let (results, _prevent) = hooks
        .fire_check_continuation(
            crate::hooks::HookEvent::UserPromptSubmit,
            &crate::hooks::HookContext {
                session_id: Some(tool_ctx.session_id.clone()),
                cwd: Some(tool_ctx.cwd.display().to_string()),
                prompt: Some(prompt_text),
                ..Default::default()
            },
        )
        .await;

    let extra_ctx = collect_hook_extra_context(&results, event_tx);
    append_hook_context(&mut effective, &extra_ctx, event_tx);
    effective
}

fn collect_hook_extra_context(results: &[crate::hooks::HookResult], event_tx: &EventTx) -> String {
    let mut extra_ctx = String::new();
    for result in results {
        if let Some(resp) = &result.response
            && let Some(ctx) = &resp.additional_context
            && !ctx.trim().is_empty()
        {
            if !extra_ctx.is_empty() {
                extra_ctx.push_str("\n\n");
            }
            extra_ctx.push_str(ctx.trim());
        }
        report_hook_stderr(result.stderr.trim(), event_tx);
    }
    extra_ctx
}

fn append_hook_context(effective: &mut String, extra_ctx: &str, event_tx: &EventTx) {
    if extra_ctx.is_empty() {
        return;
    }

    effective.push_str("\n\n# Hook-injected context\n\n");
    effective.push_str(extra_ctx);
    send_status(
        event_tx,
        format!(
            "[Hook injected {} chars of context into this turn]",
            extra_ctx.len()
        ),
    );
}

pub(super) fn report_hook_stderr(stderr: &str, event_tx: &EventTx) {
    if !stderr.is_empty() {
        send_status(event_tx, format!("[Hook stderr]\n{stderr}"));
    }
}

fn latest_user_text(messages: &[ApiMessage]) -> Option<String> {
    messages.iter().rev().find_map(|m| {
        if !matches!(m.role, Role::User) {
            return None;
        }
        m.content.iter().find_map(|b| match b {
            ContentBlock::Text { text } => Some(text.clone()),
            _ => None,
        })
    })
}
