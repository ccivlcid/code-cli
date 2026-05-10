//! Tool-call dispatcher.
//!
//! Public surface: `ToolCall`, `ToolCallResult`, `run_tool_calls`, and
//! `run_tool_calls_with_permission`. Internals split into submodules:
//!
//! - `partition` — group consecutive concurrency-safe calls into batches.
//! - `prepare` — gate each call through skill / permission / hard-mode
//!   filters before it reaches `Tool::call`.
//! - `permission` — disabled-tool / plan-mode / interactive prompt logic
//!   shared by every gate.
//! - `payload` — render permission-prompt payload structures + summaries.
//! - `batch` — concurrent and sequential runners that own the actual
//!   `Tool::call` invocations and `JoinHandle` collection.
//!
//! Why split: `orchestration.rs` is in `CLAUDE.md`'s high-risk areas list.
//! Splitting keeps each layer testable in isolation and shrinks each file
//! well under the 500-line warn threshold.

use crate::registry::ToolRegistry;
use crate::traits::ToolContext;

mod batch;
mod partition;
mod payload;
mod permission;
mod prepare;

/// Channel type for sending permission prompts to the TUI.
pub type PermissionTx = tokio::sync::mpsc::UnboundedSender<crate::traits::PermissionPrompt>;
pub type AskUserTx = tokio::sync::mpsc::UnboundedSender<crate::traits::AskUserPrompt>;

/// Tool call payload.
#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: serde_json::Value,
    pub pre_approved: bool,
}

/// Tool execution result.
#[derive(Debug)]
pub struct ToolCallResult {
    pub tool_use_id: String,
    pub tool_name: String,
    pub result: crate::traits::ToolResult,
}

/// Run tool calls (concurrent-safe tools run in parallel, the rest sequentially).
pub async fn run_tool_calls(
    tool_calls: Vec<ToolCall>,
    registry: &ToolRegistry,
    ctx: &ToolContext,
) -> Vec<ToolCallResult> {
    let mut ctx = ctx.clone();
    run_tool_calls_with_permission(tool_calls, registry, &mut ctx, None).await
}

/// Run tool calls (with the permission-prompt channel wired in).
pub async fn run_tool_calls_with_permission(
    tool_calls: Vec<ToolCall>,
    registry: &ToolRegistry,
    ctx: &mut ToolContext,
    permission_tx: Option<&PermissionTx>,
) -> Vec<ToolCallResult> {
    let mut results = Vec::new();
    let batches = partition::partition_tool_calls(&tool_calls, registry);

    for partition::ToolBatch { concurrent, calls } in batches {
        if concurrent && calls.len() > 1 {
            batch::run_concurrent_batch(calls, registry, ctx, permission_tx, &mut results).await;
        } else {
            batch::run_sequential_batch(calls, registry, ctx, permission_tx, &mut results).await;
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{PermissionMode, Tool, ToolContextUpdate, ToolOutput, ToolResult};
    use async_trait::async_trait;

    struct MockTool {
        name: &'static str,
        read_only: bool,
    }

    #[async_trait]
    impl Tool for MockTool {
        fn name(&self) -> &str {
            self.name
        }

        fn description(&self) -> &str {
            "mock"
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({ "type": "object" })
        }

        async fn call(&self, _input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
            ToolResult::text("called")
        }

        fn is_read_only(&self) -> bool {
            self.read_only
        }
    }

    struct ModeUpdateTool;

    #[async_trait]
    impl Tool for ModeUpdateTool {
        fn name(&self) -> &str {
            "ModeUpdate"
        }

        fn description(&self) -> &str {
            "updates mode"
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({ "type": "object" })
        }

        async fn call(&self, _input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
            ToolResult::text("updated").with_context_update(ToolContextUpdate {
                permission_mode: Some(PermissionMode::Plan),
                ..Default::default()
            })
        }

        fn is_read_only(&self) -> bool {
            true
        }
    }

    struct ModeProbeTool;

    #[async_trait]
    impl Tool for ModeProbeTool {
        fn name(&self) -> &str {
            "ModeProbe"
        }

        fn description(&self) -> &str {
            "reports mode"
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({ "type": "object" })
        }

        async fn call(&self, _input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
            ToolResult::text(ctx.permission_mode.as_str())
        }

        fn is_read_only(&self) -> bool {
            true
        }
    }

    fn ctx(permission_mode: PermissionMode) -> ToolContext {
        ToolContext {
            cwd: std::env::current_dir().unwrap(),
            session_id: "test-session".to_string(),
            permission_mode,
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

    #[tokio::test]
    async fn accept_edits_requires_permission_for_unknown_mutating_tool() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "McpWrite",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::AcceptEdits);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "McpWrite".to_string(),
                input: serde_json::json!({}),
                pre_approved: false,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(
            matches!(&results[0].result.output, ToolOutput::Error(e) if e.contains("Permission required"))
        );
    }

    #[tokio::test]
    async fn pre_approved_tool_skips_interactive_permission_gate() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "McpWrite",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::Default);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "McpWrite".to_string(),
                input: serde_json::json!({}),
                pre_approved: true,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(matches!(&results[0].result.output, ToolOutput::Text(t) if t == "called"));
    }

    #[tokio::test]
    async fn pre_approved_mutating_tool_is_still_blocked_in_plan_mode() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "McpWrite",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::Plan);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "McpWrite".to_string(),
                input: serde_json::json!({}),
                pre_approved: true,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(
            matches!(&results[0].result.output, ToolOutput::Error(e) if e.contains("blocked in plan mode"))
        );
    }

    #[tokio::test]
    async fn accept_edits_allows_file_edit_tools_without_prompt() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "Write",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::AcceptEdits);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "Write".to_string(),
                input: serde_json::json!({}),
                pre_approved: false,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(matches!(&results[0].result.output, ToolOutput::Text(t) if t == "called"));
    }

    #[tokio::test]
    async fn plan_mode_blocks_mutating_tools_without_prompt() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "McpWrite",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::Plan);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "McpWrite".to_string(),
                input: serde_json::json!({}),
                pre_approved: false,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(
            matches!(&results[0].result.output, ToolOutput::Error(e) if e.contains("blocked in plan mode"))
        );
    }

    #[tokio::test]
    async fn active_skill_whitelist_blocks_unlisted_tool() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool {
            name: "Bash",
            read_only: false,
        });

        let mut ctx = ctx(PermissionMode::Bypass);
        ctx.allowed_tools = Some(vec!["Read".to_string()]);
        let results = run_tool_calls_with_permission(
            vec![ToolCall {
                id: "1".to_string(),
                name: "Bash".to_string(),
                input: serde_json::json!({}),
                pre_approved: false,
            }],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(results.len(), 1);
        assert!(
            matches!(&results[0].result.output, ToolOutput::Error(e) if e.contains("not allowed by the active skill"))
        );
    }

    #[tokio::test]
    async fn context_updates_apply_to_later_tool_calls() {
        let mut registry = ToolRegistry::new();
        registry.register(ModeUpdateTool);
        registry.register(ModeProbeTool);
        let mut ctx = ctx(PermissionMode::Default);

        let results = run_tool_calls_with_permission(
            vec![
                ToolCall {
                    id: "1".to_string(),
                    name: "ModeUpdate".to_string(),
                    input: serde_json::json!({}),
                    pre_approved: false,
                },
                ToolCall {
                    id: "2".to_string(),
                    name: "ModeProbe".to_string(),
                    input: serde_json::json!({}),
                    pre_approved: false,
                },
            ],
            &registry,
            &mut ctx,
            None,
        )
        .await;

        assert_eq!(ctx.permission_mode, PermissionMode::Plan);
        assert_eq!(results.len(), 2);
        assert!(matches!(&results[1].result.output, ToolOutput::Text(t) if t == "plan"));
    }
}
