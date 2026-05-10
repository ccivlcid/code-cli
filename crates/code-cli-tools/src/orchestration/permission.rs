//! Permission gate — disabled-tool / skill-allowlist filters, plan-mode
//! hard boundaries, and the interactive permission prompt that runs on
//! `permission_tx`.
//!
//! Split from `orchestration.rs` so the permission logic can be reasoned
//! about (and tested) without dragging in the batch dispatcher.

use crate::traits::{PermissionAnswer, PermissionMode, PermissionPrompt, ToolContext, ToolResult};

use super::payload::{build_permission_payload, format_input_summary};
use super::{PermissionTx, ToolCall, ToolCallResult};

pub(super) fn reject_by_tool_context(call: &ToolCall, ctx: &ToolContext) -> Option<ToolCallResult> {
    if ctx.disabled_tools.iter().any(|tool| tool == &call.name) {
        return Some(permission_error(
            call,
            format!("Tool '{}' is disabled for this project.", call.name),
        ));
    }

    if !allowed_by_active_skills(&call.name, ctx.allowed_tools.as_deref()) {
        return Some(permission_error(
            call,
            format!("Tool '{}' is not allowed by the active skill.", call.name),
        ));
    }

    None
}

fn allowed_by_active_skills(tool_name: &str, allowed_tools: Option<&[String]>) -> bool {
    allowed_tools.is_none_or(|allowed| allowed.iter().any(|tool| tool == tool_name))
}

pub(super) fn permission_context_for_call(
    ctx: &ToolContext,
    call: &ToolCall,
    permission_tx: Option<&PermissionTx>,
) -> ToolContext {
    let mut call_ctx = ctx.clone();
    call_ctx.permission_tx = permission_tx.cloned();
    if call.pre_approved
        && !call_ctx
            .session_allowed
            .iter()
            .any(|tool| tool == &call.name)
    {
        call_ctx.session_allowed.push(call.name.clone());
    }
    call_ctx
}

pub(super) fn apply_context_update(ctx: &mut ToolContext, result: &ToolResult) {
    if let Some(update) = &result.context_update {
        ctx.apply_update(update);
    }
}

pub(super) fn enforce_hard_permission_boundaries(
    call: &ToolCall,
    is_read_only: bool,
    ctx: &ToolContext,
) -> Option<ToolCallResult> {
    if ctx.permission_mode == PermissionMode::Plan && !is_read_only {
        return Some(permission_error(
            call,
            format!(
                "Tool '{}' is blocked in plan mode because it is not read-only.",
                call.name
            ),
        ));
    }
    None
}

pub(super) async fn enforce_permission_mode(
    call: &ToolCall,
    is_read_only: bool,
    ctx: &mut ToolContext,
    permission_tx: Option<&PermissionTx>,
) -> Option<ToolCallResult> {
    if ctx.permission_mode == PermissionMode::Plan && !is_read_only {
        return Some(permission_error(
            call,
            format!(
                "Tool '{}' is blocked in plan mode because it is not read-only.",
                call.name
            ),
        ));
    }

    let auto_allowed = crate::permissions::should_auto_allow_with_approval(
        &call.name,
        is_read_only,
        ctx.permission_mode,
        ctx.approval_mode,
    );
    let session_allowed = ctx.session_allowed.iter().any(|t| t == &call.name);
    if auto_allowed || session_allowed {
        return None;
    }

    if let Some(ptx) = permission_tx {
        if ask_permission(ptx, &call.name, &call.input, ctx).await {
            return None;
        }
        return Some(permission_error(call, "Permission denied by user."));
    }

    Some(permission_error(
        call,
        format!(
            "Permission required for '{}'. Change mode with /approve.",
            call.name
        ),
    ))
}

pub(super) fn permission_error(call: &ToolCall, message: impl Into<String>) -> ToolCallResult {
    ToolCallResult {
        tool_use_id: call.id.clone(),
        tool_name: call.name.clone(),
        result: ToolResult::error(message),
    }
}

/// Ask the user for permission via the TUI channel. Returns true if allowed.
async fn ask_permission(
    permission_tx: &PermissionTx,
    tool_name: &str,
    input: &serde_json::Value,
    ctx: &mut ToolContext,
) -> bool {
    let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
    let summary = format_permission_summary(ctx, format_input_summary(tool_name, input));
    let payload = build_permission_payload(tool_name, input, ctx).await;
    let prompt = PermissionPrompt {
        tool_name: tool_name.to_string(),
        description: format_permission_description(ctx, tool_name),
        input_summary: summary,
        payload,
        response_tx: resp_tx,
    };
    if permission_tx.send(prompt).is_err() {
        return false;
    }
    match resp_rx.await {
        Ok(PermissionAnswer::Allow) => true,
        Ok(PermissionAnswer::AlwaysAllow) => {
            ctx.session_allowed.push(tool_name.to_string());
            true
        }
        _ => false,
    }
}

pub(super) fn format_permission_description(ctx: &ToolContext, tool_name: &str) -> String {
    if is_sub_agent_context(ctx) {
        format!("Allow sub-agent to execute {}?", tool_name)
    } else {
        format!("Allow {} to execute?", tool_name)
    }
}

pub(super) fn format_permission_summary(ctx: &ToolContext, summary: String) -> String {
    if is_sub_agent_context(ctx) {
        format!("Sub-agent request: {summary}")
    } else {
        summary
    }
}

fn is_sub_agent_context(ctx: &ToolContext) -> bool {
    ctx.session_id.contains("-sub-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_with_session(session_id: &str) -> ToolContext {
        ToolContext {
            cwd: std::env::current_dir().unwrap(),
            session_id: session_id.to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: crate::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        }
    }

    #[test]
    fn sub_agent_permission_prompts_are_labeled() {
        let sub_ctx = ctx_with_session("parent-sub-123");

        assert_eq!(
            format_permission_description(&sub_ctx, "Edit"),
            "Allow sub-agent to execute Edit?"
        );
        assert_eq!(
            format_permission_summary(&sub_ctx, "edit src/main.rs".to_string()),
            "Sub-agent request: edit src/main.rs"
        );
    }

    #[test]
    fn top_level_permission_prompts_keep_default_phrasing() {
        let top_ctx = ctx_with_session("top-level-session");
        assert_eq!(
            format_permission_description(&top_ctx, "Edit"),
            "Allow Edit to execute?"
        );
        assert_eq!(
            format_permission_summary(&top_ctx, "edit src/main.rs".to_string()),
            "edit src/main.rs"
        );
    }
}
