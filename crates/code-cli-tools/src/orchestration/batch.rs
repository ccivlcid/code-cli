//! Concurrent + sequential batch runners.
//!
//! Concurrent batches `tokio::spawn` each prepared call and join them; the
//! sequential path runs them one after another so context updates from the
//! N-th call apply to the (N+1)-th.

use crate::registry::ToolRegistry;
use crate::traits::{ToolContext, ToolResult};

use super::permission::apply_context_update;
use super::prepare::{PreparedToolCall, prepare_tool_call};
use super::{PermissionTx, ToolCall, ToolCallResult};

pub(super) async fn run_concurrent_batch(
    calls: Vec<ToolCall>,
    registry: &ToolRegistry,
    ctx: &mut ToolContext,
    permission_tx: Option<&PermissionTx>,
    results: &mut Vec<ToolCallResult>,
) {
    let mut handles = Vec::new();
    for call in calls {
        match prepare_tool_call(call, registry, ctx, permission_tx).await {
            Ok(prepared) => handles.push(spawn_tool_call(prepared)),
            Err(result) => results.push(result),
        }
    }
    collect_tool_handles(handles, ctx, results).await;
}

pub(super) async fn run_sequential_batch(
    calls: Vec<ToolCall>,
    registry: &ToolRegistry,
    ctx: &mut ToolContext,
    permission_tx: Option<&PermissionTx>,
    results: &mut Vec<ToolCallResult>,
) {
    for call in calls {
        match prepare_tool_call(call, registry, ctx, permission_tx).await {
            Ok(prepared) => super::prepare::run_prepared_tool_call(prepared, ctx, results).await,
            Err(result) => results.push(result),
        }
    }
}

fn spawn_tool_call(
    prepared: PreparedToolCall,
) -> (String, String, tokio::task::JoinHandle<ToolCallResult>) {
    let call_id = prepared.call.id.clone();
    let call_name = prepared.call.name.clone();
    let handle = tokio::spawn(async move {
        let result = prepared
            .tool
            .call(prepared.call.input.clone(), &prepared.run_ctx)
            .await;
        ToolCallResult {
            tool_use_id: prepared.call.id,
            tool_name: prepared.call.name,
            result,
        }
    });
    (call_id, call_name, handle)
}

async fn collect_tool_handles(
    handles: Vec<(String, String, tokio::task::JoinHandle<ToolCallResult>)>,
    ctx: &mut ToolContext,
    results: &mut Vec<ToolCallResult>,
) {
    for (tool_use_id, tool_name, handle) in handles {
        match handle.await {
            Ok(result) => {
                apply_context_update(ctx, &result.result);
                results.push(result);
            }
            Err(e) => results.push(ToolCallResult {
                tool_use_id,
                tool_name,
                result: ToolResult::error(format!("Tool task failed: {}", e)),
            }),
        }
    }
}
