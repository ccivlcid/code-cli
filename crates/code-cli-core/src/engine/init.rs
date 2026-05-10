//! Engine constructors. Splits out the verbose [`Engine::new`] / `new_inner`
//! initialisation flow (memory load, project config, graph kickoff, hooks
//! merging, system-prompt assembly) so [`super::Engine`] mod stays focused on
//! the public surface.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use tokio::sync::{Mutex, RwLock};

use code_cli_index::GraphHandle;
use code_cli_provider::LlmProvider;
use code_cli_tools::{ToolContext, ToolRegistry};

use super::Engine;
use super::prompt::build_system_prompt;
use crate::agent_tool::AgentRuntime;
use crate::config::AppConfig;
use crate::project_config::ProjectConfig;

impl Engine {
    pub fn new(
        provider: Arc<dyn LlmProvider>,
        registry: Arc<ToolRegistry>,
        config: &AppConfig,
        cwd: std::path::PathBuf,
    ) -> Self {
        Self::new_inner(provider, registry, config, cwd, None)
    }

    pub fn new_with_agent_runtime(
        provider: Arc<dyn LlmProvider>,
        registry: Arc<ToolRegistry>,
        config: &AppConfig,
        cwd: std::path::PathBuf,
        agent_runtime: AgentRuntime,
    ) -> Self {
        Self::new_inner(provider, registry, config, cwd, Some(agent_runtime))
    }

    fn new_inner(
        provider: Arc<dyn LlmProvider>,
        registry: Arc<ToolRegistry>,
        config: &AppConfig,
        cwd: std::path::PathBuf,
        agent_runtime: Option<AgentRuntime>,
    ) -> Self {
        let memory = crate::memory::ProjectMemory::load(&cwd);
        let project_config = ProjectConfig::load(&cwd);
        let graph = Arc::new(GraphHandle::new(cwd.clone()));
        let graph_injection_enabled = read_graph_injection_flag();
        // OnceCell coalesces concurrent callers; safe to call multiple times.
        graph.kick_background_build();

        // Project config overrides app config for both language and model.
        let language = project_config
            .language
            .clone()
            .unwrap_or_else(|| config.tui.language.clone());

        let mut system_prompt = build_system_prompt(&cwd, &language);
        system_prompt.push_str(&memory.format_for_prompt());
        system_prompt.push_str(&project_config.format_for_prompt());

        let hooks_arc = load_hooks_with_skills(&cwd);

        let session_id = uuid::Uuid::new_v4().to_string();

        let model = project_config
            .model
            .clone()
            .unwrap_or_else(|| config.default_provider_entry().model.clone());
        if let Some(runtime) = &agent_runtime {
            runtime.update(provider.clone(), model.clone());
            runtime.set_hooks(hooks_arc.clone());
        }

        let disabled_tools = project_config.disabled_tools.clone();
        let session_allowed = project_config.auto_approve_tools.clone();
        // User-configured approval mode wins; otherwise fall back to the
        // pre-existing default (`Off`). The TUI explicitly raises this to
        // `EditsOnly` post-construction via `Engine::set_approval_mode`.
        let approval_mode = project_config
            .approval
            .explicit_mode()
            .unwrap_or(code_cli_tools::permissions::ApprovalMode::Off);

        Self {
            provider,
            registry,
            messages: Arc::new(Mutex::new(Vec::new())),
            turn_lock: Arc::new(Mutex::new(())),
            model,
            system_prompt,
            tool_ctx: Arc::new(RwLock::new(ToolContext {
                cwd,
                session_id,
                permission_mode: code_cli_tools::PermissionMode::Default,
                session_allowed,
                disabled_tools,
                allowed_tools: None,
                read_files: Vec::new(),
                turn_id: None,
                approval_mode,
                progress: None,
                permission_tx: None,
                ask_user_tx: None,
            })),
            cancel: Arc::new(AtomicBool::new(false)),
            memory,
            hooks: hooks_arc,
            language,
            project_config,
            graph,
            graph_injection_enabled,
            agent_runtime,
            prompt_enrichment: String::new(),
            active_skills_section: String::new(),
            skill_catalog_section: String::new(),
        }
    }
}

/// Read once at init; live-toggle requires a process restart (v1 documented
/// limitation). Default is on; set `CODE_CLI_GRAPH_INJECTION=off` to disable.
fn read_graph_injection_flag() -> bool {
    std::env::var("CODE_CLI_GRAPH_INJECTION")
        .or_else(|_| std::env::var("CODE_CLI_GRAPH_INJECTION"))
        .map(|v| !v.eq_ignore_ascii_case("off"))
        .unwrap_or(true)
}

/// Load the project's hook table and merge in every registered skill's
/// `hooks:` frontmatter. Logging is best-effort; failures inside hook load
/// are surfaced via tracing but never block engine startup.
fn load_hooks_with_skills(cwd: &std::path::Path) -> Arc<crate::hooks::HookManager> {
    let mut hooks = crate::hooks::HookManager::load_from_project(cwd);
    let skill_registry = crate::skills::SkillRegistry::load(cwd);
    hooks.merge_skill_hooks(&skill_registry);
    if hooks.hook_count() > 0 {
        tracing::info!(
            "Loaded {} hooks ({} skills contributing)",
            hooks.hook_count(),
            skill_registry.len()
        );
    }
    Arc::new(hooks)
}
