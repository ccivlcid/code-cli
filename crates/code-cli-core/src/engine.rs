use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::sync::{Mutex, RwLock};

use code_cli_index::GraphHandle;
use code_cli_provider::{ApiMessage, LlmProvider};
use code_cli_tools::{ToolContext, ToolRegistry};

use crate::agent_tool::AgentRuntime;
use crate::context_package::{ContextPackageInput, estimate_context_package};
use crate::project_config::ProjectConfig;

mod helpers;
mod init;
mod prompt;
mod runtime_context;
mod session;
mod skills;
mod submit;

/// 세션 엔진 — CLI와 API 서버 모두 이것을 사용
///
/// messages는 Arc<Mutex>로 공유되어 턴 루프 완료 후 자동 동기화됨.
pub struct Engine {
    pub provider: Arc<dyn LlmProvider>,
    pub registry: Arc<ToolRegistry>,
    messages: Arc<Mutex<Vec<ApiMessage>>>,
    turn_lock: Arc<Mutex<()>>,
    pub model: String,
    pub system_prompt: String,
    /// Mutable per-session tool context. Wrapped in `Arc<RwLock<_>>` so the
    /// engine itself can be shared across tasks (e.g. an HTTP server) without
    /// an outer `Mutex<Engine>` wrapper. Most callers should `.read().await` or
    /// `.write().await`; quick sync inspections may use `.blocking_read()` only
    /// from outside any tokio runtime.
    pub tool_ctx: Arc<RwLock<ToolContext>>,
    cancel: Arc<AtomicBool>,
    pub memory: crate::memory::ProjectMemory,
    pub hooks: Arc<crate::hooks::HookManager>,
    pub language: String,
    pub project_config: ProjectConfig,
    /// Unified RAG graph handle. Lazy-built on first `GraphQuery` call;
    /// background-built at engine init via `tokio::spawn`.
    pub graph: Arc<GraphHandle>,
    /// Cached at engine init from `CODE_CLI_GRAPH_INJECTION` env var.
    /// Flip requires a process restart (live toggle not supported in v1).
    graph_injection_enabled: bool,
    agent_runtime: Option<AgentRuntime>,
    prompt_enrichment: String,
    active_skills_section: String,
    skill_catalog_section: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionLoadReport {
    pub session_id_changed: bool,
    pub cwd_changed: bool,
    pub model_changed: bool,
    pub provider_mismatch: Option<(String, String)>,
    pub model_mismatch: Option<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextUsageBreakdown {
    pub overhead_tokens: usize,
    pub system_tokens: usize,
    pub message_tokens: usize,
    pub tool_tokens: usize,
    pub wrapper_tokens: usize,
    pub window_tokens: usize,
    pub system_prompt_sent: bool,
    pub native_tools_sent: bool,
    /// Runtime-aware total. For API providers this equals the sum of the
    /// per-component fields. For WRAP CLI providers this reflects the actual
    /// flattened-prompt token count (after any input-budget truncation), so
    /// it can diverge from the structural sum — that divergence is the
    /// point.
    pub total_tokens: usize,
}

impl ContextUsageBreakdown {
    pub fn used_tokens(&self) -> usize {
        self.total_tokens
    }

    /// Pressure bucket using the same thresholds that drive auto-compaction,
    /// so the displayed status cannot disagree with what code-cli is about to
    /// do to the conversation.
    pub fn health(&self) -> crate::context_budget::ContextHealth {
        crate::context_budget::classify_context_health(self.used_tokens(), self.window_tokens)
    }
}

impl Engine {
    pub fn set_provider_model(&mut self, provider: Arc<dyn LlmProvider>, model: String) {
        self.provider = provider;
        self.model = model;
        self.sync_agent_runtime();
    }

    /// Override the diff-approval gate at runtime. The TUI calls this with
    /// `ApprovalMode::EditsOnly` at startup to enable Cursor-style "show
    /// diff before applying" behavior; `--auto-approve` calls it with
    /// `Off` to disable. A user-supplied `[approval]` block in
    /// `project.toml` already wins at engine construction — this setter
    /// is only for runtime defaults that depend on the entry point.
    pub fn set_approval_mode_default(&self, mode: code_cli_tools::permissions::ApprovalMode) {
        // Only raise from `Off`. If the user has explicitly chosen a mode
        // via project.toml (which loads as a non-default value), do not
        // overwrite their choice.
        if let Ok(mut ctx) = self.tool_ctx.try_write()
            && ctx.approval_mode == code_cli_tools::permissions::ApprovalMode::Off
        {
            ctx.approval_mode = mode;
        }
    }

    /// Force an approval mode regardless of user config. Used by the
    /// `--auto-approve` flag to set `Off` and by tests / power users who
    /// want to override the project setting for one session.
    pub fn force_approval_mode(&self, mode: code_cli_tools::permissions::ApprovalMode) {
        if let Ok(mut ctx) = self.tool_ctx.try_write() {
            ctx.approval_mode = mode;
        }
    }

    pub fn set_model(&mut self, model: String) {
        self.model = model;
        self.sync_agent_runtime();
    }

    pub fn current_model(&self) -> &str {
        &self.model
    }

    /// Reload the lifecycle hook table from disk and skill frontmatter.
    ///
    /// Reads `.code-cli/settings.local.json`, `.code-cli/settings.json`,
    /// `.code-cli/hooks.toml`, then merges every skill's `hooks:` section.
    /// The resulting `Arc<HookManager>` is swapped in atomically and pushed to
    /// the agent runtime so sub-agents see the updated table on their next
    /// invocation. Returns the new total hook registration count.
    pub fn reload_hooks(&mut self) -> usize {
        let Ok(ctx) = self.tool_ctx.try_read() else {
            return self.hooks.hook_count();
        };
        let cwd = ctx.cwd.clone();
        drop(ctx);
        let mut hooks = crate::hooks::HookManager::load_from_project(&cwd);
        let skill_registry = crate::skills::SkillRegistry::load(&cwd);
        hooks.merge_skill_hooks(&skill_registry);
        let count = hooks.hook_count();
        let arc = Arc::new(hooks);
        self.hooks = arc.clone();
        if let Some(runtime) = &self.agent_runtime {
            runtime.set_hooks(arc);
        }
        count
    }

    fn sync_agent_runtime(&self) {
        if let Some(runtime) = &self.agent_runtime {
            runtime.update(self.provider.clone(), self.model.clone());
        }
    }

    /// Replace the graph handle. Mirrors the `set_hooks` setter pattern.
    ///
    /// Call this after `Engine::new_with_agent_runtime` to wire in the shared
    /// `Arc<GraphHandle>` that the tool registry also holds.
    pub fn attach_graph(&mut self, handle: Arc<GraphHandle>) {
        self.graph = handle;
    }

    /// Whether graph-context injection is enabled (cached from env var at init).
    pub fn graph_injection_enabled(&self) -> bool {
        self.graph_injection_enabled
    }

    /// Override the graph injection flag. Test-only — avoids env-var mutation races.
    #[cfg(test)]
    pub fn set_graph_injection_enabled(&mut self, enabled: bool) {
        self.graph_injection_enabled = enabled;
    }

    /// Get a clone of the shared messages handle (for background tasks).
    pub fn messages_handle(&self) -> Arc<Mutex<Vec<ApiMessage>>> {
        self.messages.clone()
    }

    /// 메시지 히스토리 개수
    pub async fn message_count(&self) -> usize {
        self.messages.lock().await.len()
    }

    pub fn try_context_usage(&self) -> Option<(usize, usize)> {
        let usage = self.try_context_usage_breakdown()?;
        Some((usage.used_tokens(), usage.window_tokens))
    }

    pub fn try_context_usage_breakdown(&self) -> Option<ContextUsageBreakdown> {
        let messages = self.messages.try_lock().ok()?;
        let tool_ctx = self.tool_ctx.try_read().ok()?;
        let estimate = estimate_context_package(ContextPackageInput {
            messages: &messages,
            system_prompt: &self.system_prompt,
            provider: self.provider.as_ref(),
            registry: self.registry.as_ref(),
            model: &self.model,
            tool_ctx: &tool_ctx,
        });

        Some(ContextUsageBreakdown {
            overhead_tokens: estimate.overhead_tokens,
            system_tokens: estimate.system_tokens,
            message_tokens: estimate.message_tokens,
            tool_tokens: estimate.tool_tokens,
            wrapper_tokens: estimate.wrapper_tokens,
            window_tokens: estimate.active_budget_tokens,
            system_prompt_sent: estimate.system_prompt_sent,
            native_tools_sent: estimate.native_tools_sent,
            total_tokens: estimate.total_tokens,
        })
    }

    /// Clear the live conversation and per-conversation tool context.
    ///
    /// This is intentionally stronger than clearing `messages` alone. The
    /// tool context carries session-scoped state such as read-before-edit
    /// file tracking and "always allow this tool" approvals; keeping those
    /// after `/clear` makes the visible chat look fresh while the next turn
    /// still inherits old execution context.
    pub async fn clear_messages(&self) {
        self.cancel();
        let _turn_guard = self.turn_lock.lock().await;
        self.messages.lock().await.clear();
        let mut ctx = self.tool_ctx.write().await;
        ctx.session_id = uuid::Uuid::new_v4().to_string();
        ctx.session_allowed = self.project_config.auto_approve_tools.clone();
        ctx.read_files.clear();
        ctx.turn_id = None;
    }

    /// Enrich system prompt with additional context (e.g. git state)
    pub fn enrich_system_prompt(&mut self, extra: &str) {
        if !extra.is_empty() {
            self.prompt_enrichment.push_str(extra);
            self.system_prompt.push_str(extra);
        }
    }
}

#[cfg(test)]
mod tests;

// Submodules contain the bulk of `impl Engine`:
// - `init`: `new`, `new_with_agent_runtime`, internal `new_inner`.
// - `submit`: `submit`, `submit_with_content`, `cancel`.
// - `runtime_context`: `build_prompt_with_context`, `provider_runtime_section`.
// - `session`: session id / cwd / system prompt rebuild on session swap.
// - `skills`: `set_active_skills`, `set_skill_catalog`.
