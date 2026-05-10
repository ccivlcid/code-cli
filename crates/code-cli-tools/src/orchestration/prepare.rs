//! Pre-flight: turn a `ToolCall` into a `PreparedToolCall` after running
//! every gate (skill allowlist, plan-mode boundary, permission prompt,
//! tool-specific `check_permissions`). Errors flow back as `ToolCallResult`s
//! so the dispatcher can keep call-order intact.

use std::sync::Arc;

use crate::registry::ToolRegistry;
use crate::traits::{Tool, ToolContext, ToolResult};

use super::permission::{
    apply_context_update, enforce_hard_permission_boundaries, enforce_permission_mode,
    permission_context_for_call, permission_error, reject_by_tool_context,
};
use super::{PermissionTx, ToolCall, ToolCallResult};

pub(super) struct PreparedToolCall {
    pub(super) call: ToolCall,
    pub(super) tool: Arc<dyn Tool>,
    pub(super) run_ctx: ToolContext,
}

pub(super) async fn prepare_tool_call(
    call: ToolCall,
    registry: &ToolRegistry,
    ctx: &mut ToolContext,
    permission_tx: Option<&PermissionTx>,
) -> Result<PreparedToolCall, ToolCallResult> {
    if let Some(result) = reject_by_tool_context(&call, ctx) {
        return Err(result);
    }
    let Some(tool) = registry.find(&call.name) else {
        return Err(unknown_tool_error(&call));
    };
    if let Some(result) = enforce_hard_permission_boundaries(&call, tool.is_read_only(), ctx) {
        return Err(result);
    }
    if !call.pre_approved
        && let Some(result) =
            enforce_permission_mode(&call, tool.is_read_only(), ctx, permission_tx).await
    {
        return Err(result);
    }
    let run_ctx = permission_context_for_call(ctx, &call, permission_tx);
    if let crate::traits::PermissionResult::Deny { reason } =
        tool.check_permissions(&call.input, &run_ctx).await
    {
        return Err(permission_error(
            &call,
            format!("Permission denied: {reason}"),
        ));
    }
    Ok(PreparedToolCall {
        call,
        tool,
        run_ctx,
    })
}

pub(super) async fn run_prepared_tool_call(
    prepared: PreparedToolCall,
    ctx: &mut ToolContext,
    results: &mut Vec<ToolCallResult>,
) {
    let result = prepared
        .tool
        .call(prepared.call.input.clone(), &prepared.run_ctx)
        .await;
    apply_context_update(ctx, &result);
    results.push(ToolCallResult {
        tool_use_id: prepared.call.id,
        tool_name: prepared.call.name,
        result,
    });
}

pub(super) fn unknown_tool_error(call: &ToolCall) -> ToolCallResult {
    ToolCallResult {
        tool_use_id: call.id.clone(),
        tool_name: call.name.clone(),
        result: ToolResult::error(format!("Unknown tool: {}", call.name)),
    }
}
