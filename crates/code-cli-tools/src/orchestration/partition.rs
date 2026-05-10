//! Splits a flat tool-call list into batches that share concurrency-safety.
//!
//! Concurrency-safe tools (`Tool::is_concurrency_safe()`) batch with
//! consecutive concurrency-safe siblings; the rest run one-at-a-time. This
//! preserves user-visible call order while letting `Read` / `Grep` / `Glob`
//! fan out in parallel.

use crate::registry::ToolRegistry;

use super::ToolCall;

pub(super) struct ToolBatch {
    pub(super) concurrent: bool,
    pub(super) calls: Vec<ToolCall>,
}

pub(super) fn partition_tool_calls(calls: &[ToolCall], registry: &ToolRegistry) -> Vec<ToolBatch> {
    let mut batches: Vec<ToolBatch> = Vec::new();

    for call in calls {
        let is_safe = registry
            .find(&call.name)
            .map(|t| t.is_concurrency_safe())
            .unwrap_or(false);

        match batches.last_mut() {
            Some(batch) if batch.concurrent == is_safe => {
                batch.calls.push(call.clone());
            }
            _ => {
                batches.push(ToolBatch {
                    concurrent: is_safe,
                    calls: vec![call.clone()],
                });
            }
        }
    }

    batches
}
