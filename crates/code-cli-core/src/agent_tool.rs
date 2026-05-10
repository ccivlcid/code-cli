use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use code_cli_provider::LlmProvider;
use code_cli_tools::traits::{Tool, ToolContext, ToolResult};
use code_cli_tools::{
    ToolRegistry, bash::BashTool, file_edit::FileEditTool, file_read::FileReadTool,
    file_write::FileWriteTool, glob::GlobTool, grep::GrepTool, web_fetch::WebFetchTool,
    web_search::WebSearchTool,
};

use crate::query::{TurnEvent, TurnParams, run_turn_loop};

/// Coarse model-size bucket used for automatic per-role model selection.
/// `Heavy` picks the largest variant of the parent model's family (deep
/// reasoning), `Standard` the mid-tier, `Light` the fastest cheapest one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSize {
    Light,
    Standard,
    Heavy,
}

/// Catalog entry for a specialized sub-agent role. The model picks one of
/// these by passing `role: "<name>"` in the AgentTool input; the role's
/// `system_prompt` is appended to the base sub-agent prompt so the
/// sub-agent runs with a focused mandate (e.g. review-only, plan-only,
/// minimum-fix, etc.). Backwards-compatible: omitting `role` keeps the
/// existing generic-sub-agent behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentRoleSpec {
    pub name: &'static str,
    pub summary: &'static str,
    pub system_prompt: &'static str,
    /// Free-text hint about which model size suits this role best. Surfaced
    /// in tool descriptions and `/agents` listings.
    pub model_hint: &'static str,
    /// Structured size hint used by `select_model_for_size` to pick a
    /// concrete model from the parent model's family when the caller does
    /// not pass an explicit `model` override.
    pub model_size: ModelSize,
}

/// Seed catalog of specialized sub-agent roles. Order is the order shown
/// in tool descriptions and `/agents` listings.
pub const AGENT_ROLES: &[AgentRoleSpec] = &[
    AgentRoleSpec {
        name: "code-reviewer",
        summary: "Severity-rated code review (blocker / major / minor) with file:line citations.",
        system_prompt: "Role: code reviewer.\n\
             Focus on correctness, security, and clarity. \
             Group findings by severity (blocker / major / minor) and cite file:line for every issue. \
             Suggest concrete fixes. Do not modify files unless the user explicitly asks for an inline patch.",
        model_hint: "Standard — careful reading without paying for top-tier reasoning.",
        model_size: ModelSize::Standard,
    },
    AgentRoleSpec {
        name: "debugger",
        summary: "Reproduce bug → isolate root cause → propose the minimum fix.",
        system_prompt: "Role: debugger.\n\
             Reproduce the reported bug, isolate the root cause with evidence, \
             then propose the smallest possible fix that resolves the root cause. \
             Do not refactor beyond what the fix requires.",
        model_hint: "Heavy — deep reasoning across stack traces.",
        model_size: ModelSize::Heavy,
    },
    AgentRoleSpec {
        name: "planner",
        summary: "Draft a concise numbered plan (3-7 steps). Read-only, no execution.",
        system_prompt: "Role: planner.\n\
             Draft a concise numbered plan (3-7 steps) for the task. \
             DO NOT execute commands and DO NOT modify files. \
             Output the plan only. If the request is vague, state your interpretation explicitly at the top.",
        model_hint: "Heavy — strategic thinking.",
        model_size: ModelSize::Heavy,
    },
    AgentRoleSpec {
        name: "executor",
        summary: "Implement a small focused change quickly. No refactor beyond the ask.",
        system_prompt: "Role: executor.\n\
             Implement the requested change. Do not refactor beyond what is asked. \
             Do not add features the user did not request. \
             Verify with the simplest check that proves the change works.",
        model_hint: "Light — fast iteration on small diffs.",
        model_size: ModelSize::Light,
    },
];

/// Look up a role spec by name. Returns `None` for unknown names so the
/// caller can choose to fall back to the generic sub-agent prompt.
pub fn role_spec(name: &str) -> Option<&'static AgentRoleSpec> {
    AGENT_ROLES.iter().find(|spec| spec.name == name)
}

/// Pick a concrete model from `parent_model`'s family that matches the
/// requested `size`. Returns the original `parent_model` when the family
/// is unknown (custom / local / Cursor "auto") or already matches the
/// requested size — so unknown-family parents stay untouched and a Heavy
/// role under an Opus parent does not pointlessly reassign to itself.
///
/// Heuristic family detection: substring match on the parent model name.
/// This keeps the lookup table local to this crate; if model naming
/// conventions change, the test suite should catch the regression.
pub fn select_model_for_size(parent_model: &str, size: ModelSize) -> String {
    let parent_lower = parent_model.to_ascii_lowercase();
    // Family detection by canonical prefix only — every provider entry in
    // `KNOWN_PROVIDERS` ships full model names (`claude-opus-4-7`,
    // `gpt-5.4`, `gemini-3.1-pro-preview`). Dropping bare-alias matching
    // keeps the table symmetric across providers and avoids accidentally
    // rewriting user-named checkpoints (`opus-finetune-internal`,
    // `flash-team`, etc.) to a stock variant.
    let candidate = if parent_lower.contains("claude") {
        Some(match size {
            ModelSize::Heavy => "claude-opus-4-7",
            ModelSize::Standard => "claude-sonnet-4-6",
            ModelSize::Light => "claude-haiku-4-5",
        })
    } else if parent_lower.starts_with("gpt-") {
        Some(match size {
            ModelSize::Heavy => "gpt-5.4",
            ModelSize::Standard => "gpt-5.2",
            ModelSize::Light => "gpt-5.4-nano",
        })
    } else if parent_lower.contains("gemini") {
        Some(match size {
            ModelSize::Heavy => "gemini-3.1-pro-preview",
            ModelSize::Standard => "gemini-3-flash-preview",
            ModelSize::Light => "gemini-3.1-flash-lite-preview",
        })
    } else {
        None
    };

    match candidate {
        Some(m) if m != parent_model => m.to_string(),
        _ => parent_model.to_string(),
    }
}

/// Compose the sub-agent's system prompt. The base half is always the
/// generic "you are a sub-agent" framing plus the working directory; the
/// optional role spec is appended verbatim so role-specific guidance ends
/// up in the same conversation slot the model already trusts.
fn build_system_prompt(role: Option<&AgentRoleSpec>, cwd: &Path) -> String {
    let base = format!(
        "You are a sub-agent of code-cli. Complete the following task concisely.\n\
         Working directory: {}",
        cwd.display()
    );
    match role {
        Some(spec) => format!("{base}\n\n{prompt}", prompt = spec.system_prompt),
        None => base,
    }
}

#[derive(Clone)]
pub struct AgentRuntime {
    inner: Arc<RwLock<AgentRuntimeState>>,
}

#[derive(Clone)]
pub struct AgentRuntimeState {
    pub provider: Arc<dyn LlmProvider>,
    pub model: String,
    /// Parent's hook manager. Sub-agents fire `SubagentStop` here when their
    /// turn loop terminates.
    pub hooks: Arc<crate::hooks::HookManager>,
}

impl AgentRuntime {
    pub fn new(provider: Arc<dyn LlmProvider>, model: String) -> Self {
        Self {
            inner: Arc::new(RwLock::new(AgentRuntimeState {
                provider,
                model,
                hooks: Arc::new(crate::hooks::HookManager::default()),
            })),
        }
    }

    pub fn update(&self, provider: Arc<dyn LlmProvider>, model: String) {
        match self.inner.write() {
            Ok(mut guard) => {
                guard.provider = provider;
                guard.model = model;
            }
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                guard.provider = provider;
                guard.model = model;
            }
        }
    }

    /// Inject the parent engine's hook manager so sub-agents inherit hooks.
    pub fn set_hooks(&self, hooks: Arc<crate::hooks::HookManager>) {
        match self.inner.write() {
            Ok(mut guard) => guard.hooks = hooks,
            Err(poisoned) => poisoned.into_inner().hooks = hooks,
        }
    }

    fn snapshot(&self) -> AgentRuntimeState {
        match self.inner.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

/// AgentTool spawns a sub-agent with its own turn loop.
///
/// The sub-agent gets the standard tool set (minus AgentTool itself to prevent
/// infinite recursion). It runs independently and returns its complete output
/// as a single text result.
pub struct AgentTool {
    runtime: AgentRuntime,
}

impl AgentTool {
    pub fn new(runtime: AgentRuntime) -> Self {
        Self { runtime }
    }

    /// Build a fresh tool registry for the sub-agent.
    /// AgentTool is intentionally excluded to prevent infinite recursion.
    fn build_sub_registry() -> ToolRegistry {
        let mut reg = ToolRegistry::new();
        reg.register(BashTool);
        reg.register(FileReadTool);
        reg.register(FileWriteTool);
        reg.register(FileEditTool);
        reg.register(GrepTool);
        reg.register(GlobTool);
        reg.register(WebFetchTool);
        reg.register(WebSearchTool);
        reg
    }
}

#[async_trait]
impl Tool for AgentTool {
    fn name(&self) -> &str {
        "Agent"
    }

    fn description(&self) -> &str {
        "Launch a sub-agent to handle a complex task. \
         The agent runs independently with its own conversation and tool access. \
         Use this to parallelize work or delegate a self-contained sub-task. \
         Optionally specify `role` to specialize the sub-agent: \
         code-reviewer, debugger, planner, executor."
    }

    fn input_schema(&self) -> serde_json::Value {
        let role_names: Vec<&'static str> = AGENT_ROLES.iter().map(|r| r.name).collect();
        let role_descriptions = AGENT_ROLES
            .iter()
            .map(|r| format!("- {}: {}", r.name, r.summary))
            .collect::<Vec<_>>()
            .join("\n");
        serde_json::json!({
            "type": "object",
            "properties": {
                "prompt": {
                    "type": "string",
                    "description": "The task for the sub-agent to perform"
                },
                "model": {
                    "type": "string",
                    "description": "Model override for the sub-agent (optional, defaults to parent model)"
                },
                "role": {
                    "type": "string",
                    "enum": role_names,
                    "description": format!(
                        "Optional role specialization. When set, prepends a role-specific \
                         system prompt so the sub-agent runs with a focused mandate.\n{}",
                        role_descriptions
                    )
                }
            },
            "required": ["prompt"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let prompt = match input.get("prompt").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => return ToolResult::error("Missing required 'prompt' parameter"),
        };

        let runtime = self.runtime.snapshot();
        let role = input
            .get("role")
            .and_then(|v| v.as_str())
            .and_then(role_spec);
        // Model selection priority:
        //   1. Explicit `model` input → use it verbatim.
        //   2. role.model_size mapped against the parent model's family.
        //   3. Parent model unchanged.
        let model = match input.get("model").and_then(|v| v.as_str()) {
            Some(explicit) => explicit.to_string(),
            None => match role {
                Some(spec) => select_model_for_size(&runtime.model, spec.model_size),
                None => runtime.model.clone(),
            },
        };
        let system_prompt = build_system_prompt(role, &ctx.cwd);

        let sub_session_id = format!("{}-sub-{}", ctx.session_id, uuid::Uuid::new_v4());

        let tool_ctx = ToolContext {
            cwd: ctx.cwd.clone(),
            session_id: sub_session_id,
            permission_mode: ctx.permission_mode,
            session_allowed: ctx.session_allowed.clone(),
            disabled_tools: ctx.disabled_tools.clone(),
            allowed_tools: ctx.allowed_tools.clone(),
            read_files: ctx.read_files.clone(),
            turn_id: ctx.turn_id.clone(),
            approval_mode: ctx.approval_mode,
            progress: ctx.progress.clone(),
            permission_tx: ctx.permission_tx.clone(),
            ask_user_tx: ctx.ask_user_tx.clone(),
        };

        let registry = Arc::new(Self::build_sub_registry());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let prompt_preview = preview_text(&prompt, 96);
        report_agent_progress(ctx, &format!("[agent-tool] Started: {prompt_preview}"));

        let mut messages = vec![code_cli_provider::ApiMessage {
            role: code_cli_provider::Role::User,
            content: vec![code_cli_provider::ContentBlock::Text { text: prompt }],
        }];

        let sub_hooks = runtime.hooks.clone();
        let turn = run_turn_loop(TurnParams {
            messages: &mut messages,
            system_prompt: &system_prompt,
            provider: runtime.provider,
            registry,
            tool_ctx: &tool_ctx,
            model: &model,
            event_tx: tx,
            cancel,
            hooks: sub_hooks.clone(),
            permission_tx: ctx.permission_tx.clone(),
            ask_user_tx: ctx.ask_user_tx.clone(),
        });
        tokio::pin!(turn);

        let mut output = String::new();
        let result = loop {
            tokio::select! {
                event = rx.recv() => {
                    if let Some(event) = event {
                        collect_sub_agent_event(&event, &mut output, ctx);
                    }
                }
                result = &mut turn => break result,
            }
        };

        // SubagentStop fires when this sub-agent's turn loop terminates.
        // Hooks may emit `additionalContext` or veto continuation, but we run
        // them in observation mode here (the sub-agent has already finished).
        sub_hooks
            .fire(
                crate::hooks::HookEvent::SubagentStop,
                &crate::hooks::HookContext {
                    session_id: Some(tool_ctx.session_id.clone()),
                    cwd: Some(tool_ctx.cwd.display().to_string()),
                    ..Default::default()
                },
            )
            .await;

        // Drain the channel after run_turn_loop completes
        rx.close();
        while let Some(event) = rx.recv().await {
            collect_sub_agent_event(&event, &mut output, ctx);
        }

        if let Err(e) = result {
            report_agent_progress(ctx, &format!("[agent-tool] Failed: {e}"));
            return ToolResult::error(format!("Sub-agent failed: {}", e));
        }
        report_agent_progress(ctx, &format!("[agent-tool] Completed: {prompt_preview}"));

        if output.is_empty() {
            return ToolResult::text("Sub-agent completed with no output.");
        }

        // Truncate to avoid overwhelming the parent context window
        if output.len() > 50_000 {
            // Safe UTF-8 boundary truncation
            let mut end = 50_000;
            while !output.is_char_boundary(end) && end > 0 {
                end -= 1;
            }
            output.truncate(end);
            output.push_str("\n[Output truncated]");
        }

        ToolResult::text(output)
    }

    /// Sub-agents can safely run concurrently.
    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn is_read_only(&self) -> bool {
        false
    }
}

fn collect_sub_agent_event(event: &TurnEvent, output: &mut String, ctx: &ToolContext) {
    match event {
        TurnEvent::TextDelta(text) => output.push_str(text),
        TurnEvent::ToolStart { name, .. } => {
            output.push_str(&format!("\n[Tool: {}]\n", name));
            report_agent_progress(ctx, &format!("[agent-tool] Tool started: {name}"));
        }
        TurnEvent::ToolResult {
            name,
            summary,
            is_error,
            ..
        } => {
            let prefix = if *is_error { "ERROR" } else { "OK" };
            output.push_str(&format!("[{}: {} -> {}]\n", prefix, name, summary));
            let status = if *is_error { "Tool error" } else { "Tool ok" };
            report_agent_progress(
                ctx,
                &format!(
                    "[agent-tool] {status}: {name} -> {}",
                    preview_text(summary, 96)
                ),
            );
        }
        TurnEvent::Error(msg) => {
            output.push_str(&format!("[Error: {}]\n", msg));
            report_agent_progress(
                ctx,
                &format!("[agent-tool] Error: {}", preview_text(msg, 96)),
            );
        }
        _ => {}
    }
}

fn report_agent_progress(ctx: &ToolContext, message: &str) {
    if let Some(progress) = &ctx.progress {
        progress.report(message);
    }
}

fn preview_text(text: &str, max_chars: usize) -> String {
    let mut preview = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if preview.chars().count() > max_chars {
        preview = preview.chars().take(max_chars.saturating_sub(3)).collect();
        preview.push_str("...");
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use code_cli_provider::{
        CompletionRequest, ProviderError, StopReason, StreamEvent, StreamResult,
    };
    use code_cli_tools::ToolOutput;
    use code_cli_tools::traits::{PermissionMode, Tool, ToolProgress};
    use futures::stream;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CapturingProvider {
        name: String,
        seen: Arc<Mutex<Vec<String>>>,
    }

    struct PermissionToolProvider {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl LlmProvider for CapturingProvider {
        fn name(&self) -> &str {
            &self.name
        }

        async fn stream_completion(
            &self,
            request: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            let marker = format!("{}:{}", self.name, request.model);
            self.seen.lock().unwrap().push(marker.clone());
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamEvent::TextDelta { text: marker }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::EndTurn,
                }),
            ])))
        }

        fn context_window(&self, _model: &str) -> u32 {
            100_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            4_000
        }
    }

    #[async_trait]
    impl LlmProvider for PermissionToolProvider {
        fn name(&self) -> &str {
            "permission-tool-provider"
        }

        async fn stream_completion(
            &self,
            _request: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Ok(Box::pin(stream::iter(vec![
                    Ok(StreamEvent::ToolUseComplete {
                        id: "toolu_edit".to_string(),
                        name: "Edit".to_string(),
                        input: serde_json::json!({
                            "file_path": "src/main.rs",
                            "old_string": "old",
                            "new_string": "new",
                        }),
                    }),
                    Ok(StreamEvent::MessageStop {
                        stop_reason: StopReason::ToolUse,
                    }),
                ])));
            }
            Ok(Box::pin(stream::iter(vec![
                Ok(StreamEvent::TextDelta {
                    text: "finished".to_string(),
                }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::EndTurn,
                }),
            ])))
        }

        fn context_window(&self, _model: &str) -> u32 {
            100_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            4_000
        }
    }

    fn provider(name: &str, seen: Arc<Mutex<Vec<String>>>) -> Arc<dyn LlmProvider> {
        Arc::new(CapturingProvider {
            name: name.to_string(),
            seen,
        })
    }

    fn tool_context() -> ToolContext {
        ToolContext {
            cwd: std::path::PathBuf::from("."),
            session_id: "parent".to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        }
    }

    struct CapturingProgress {
        messages: Arc<Mutex<Vec<String>>>,
    }

    impl ToolProgress for CapturingProgress {
        fn report(&self, message: &str) {
            self.messages.lock().unwrap().push(message.to_string());
        }
    }

    #[test]
    fn role_spec_returns_none_for_unknown_name() {
        assert!(role_spec("nonexistent").is_none());
        assert!(role_spec("").is_none());
    }

    #[test]
    fn role_spec_returns_each_seed_role_by_name() {
        for spec in AGENT_ROLES {
            let looked_up = role_spec(spec.name).expect("seed role should resolve");
            assert_eq!(looked_up.name, spec.name);
            assert!(!looked_up.system_prompt.is_empty());
            assert!(!looked_up.summary.is_empty());
            assert!(!looked_up.model_hint.is_empty());
        }
    }

    #[test]
    fn seed_role_catalog_covers_planned_roles() {
        let names: Vec<&str> = AGENT_ROLES.iter().map(|r| r.name).collect();
        for expected in ["code-reviewer", "debugger", "planner", "executor"] {
            assert!(
                names.contains(&expected),
                "seed catalog missing role: {expected}"
            );
        }
    }

    #[test]
    fn build_system_prompt_falls_back_to_base_without_role() {
        let cwd = std::path::PathBuf::from("/tmp/work");
        let prompt = build_system_prompt(None, &cwd);

        assert!(prompt.contains("You are a sub-agent of code-cli"));
        assert!(prompt.contains("/tmp/work"));
        assert!(!prompt.contains("Role:"));
    }

    #[test]
    fn build_system_prompt_appends_role_prompt_when_set() {
        let cwd = std::path::PathBuf::from("/tmp/work");
        let role = role_spec("planner").expect("planner role");
        let prompt = build_system_prompt(Some(role), &cwd);

        assert!(prompt.contains("You are a sub-agent of code-cli"));
        assert!(prompt.contains("/tmp/work"));
        assert!(prompt.contains("Role: planner"));
        assert!(prompt.contains("DO NOT execute commands"));
    }

    #[test]
    fn select_model_for_size_picks_anthropic_variants_from_claude_parent() {
        assert_eq!(
            select_model_for_size("claude-opus-4-7", ModelSize::Light),
            "claude-haiku-4-5"
        );
        assert_eq!(
            select_model_for_size("claude-sonnet-4-6", ModelSize::Heavy),
            "claude-opus-4-7"
        );
        // Already the right size — no churn.
        assert_eq!(
            select_model_for_size("claude-opus-4-7", ModelSize::Heavy),
            "claude-opus-4-7"
        );
    }

    #[test]
    fn select_model_for_size_picks_openai_variants_from_gpt_parent() {
        assert_eq!(
            select_model_for_size("gpt-5.4", ModelSize::Light),
            "gpt-5.4-nano"
        );
        assert_eq!(
            select_model_for_size("gpt-5.2", ModelSize::Heavy),
            "gpt-5.4"
        );
    }

    #[test]
    fn select_model_for_size_picks_gemini_variants_from_gemini_parent() {
        assert_eq!(
            select_model_for_size("gemini-3-flash-preview", ModelSize::Heavy),
            "gemini-3.1-pro-preview"
        );
        assert_eq!(
            select_model_for_size("gemini-3.1-pro-preview", ModelSize::Light),
            "gemini-3.1-flash-lite-preview"
        );
    }

    #[test]
    fn select_model_for_size_leaves_unknown_families_untouched() {
        // Custom / local / Cursor "auto" — no mapping table, return parent.
        assert_eq!(
            select_model_for_size("qwen2.5-coder:latest", ModelSize::Heavy),
            "qwen2.5-coder:latest"
        );
        assert_eq!(select_model_for_size("auto", ModelSize::Light), "auto");
    }

    #[tokio::test]
    async fn call_uses_latest_runtime_provider_and_model() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let runtime = AgentRuntime::new(provider("old", seen.clone()), "old-model".to_string());
        let tool = AgentTool::new(runtime.clone());

        runtime.update(provider("new", seen.clone()), "new-model".to_string());
        let result = tool
            .call(serde_json::json!({ "prompt": "check" }), &tool_context())
            .await;

        assert!(!result.is_error());
        assert_eq!(result.content(), "new:new-model");
        assert_eq!(*seen.lock().unwrap(), vec!["new:new-model"]);
    }

    #[tokio::test]
    async fn call_picks_role_sized_model_when_no_override_given() {
        // executor is Light → claude-haiku-4-5 from the claude-* family.
        let seen = Arc::new(Mutex::new(Vec::new()));
        let runtime = AgentRuntime::new(
            provider("anthropic", seen.clone()),
            "claude-opus-4-7".to_string(),
        );
        let tool = AgentTool::new(runtime);

        let result = tool
            .call(
                serde_json::json!({ "prompt": "ship a small fix", "role": "executor" }),
                &tool_context(),
            )
            .await;

        assert!(!result.is_error());
        assert_eq!(result.content(), "anthropic:claude-haiku-4-5");
        assert_eq!(*seen.lock().unwrap(), vec!["anthropic:claude-haiku-4-5"]);
    }

    #[tokio::test]
    async fn call_keeps_explicit_model_override_even_with_role() {
        // Explicit `model` always wins over role-based size selection.
        let seen = Arc::new(Mutex::new(Vec::new()));
        let runtime = AgentRuntime::new(
            provider("anthropic", seen.clone()),
            "claude-opus-4-7".to_string(),
        );
        let tool = AgentTool::new(runtime);

        let result = tool
            .call(
                serde_json::json!({
                    "prompt": "review this",
                    "role": "executor",
                    "model": "claude-opus-4-7",
                }),
                &tool_context(),
            )
            .await;

        assert!(!result.is_error());
        assert_eq!(result.content(), "anthropic:claude-opus-4-7");
    }

    #[tokio::test]
    async fn call_keeps_model_override_with_latest_provider() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let runtime = AgentRuntime::new(provider("old", seen.clone()), "old-model".to_string());
        let tool = AgentTool::new(runtime.clone());

        runtime.update(provider("new", seen.clone()), "new-model".to_string());
        let result = tool
            .call(
                serde_json::json!({ "prompt": "check", "model": "override-model" }),
                &tool_context(),
            )
            .await;

        assert!(matches!(result.output, ToolOutput::Text(_)));
        assert_eq!(result.content(), "new:override-model");
        assert_eq!(*seen.lock().unwrap(), vec!["new:override-model"]);
    }

    #[tokio::test]
    async fn call_reports_agent_tool_start_and_completion_progress() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let progress_messages = Arc::new(Mutex::new(Vec::new()));
        let runtime = AgentRuntime::new(provider("sub", seen), "model".to_string());
        let tool = AgentTool::new(runtime);
        let mut ctx = tool_context();
        ctx.progress = Some(Arc::new(CapturingProgress {
            messages: progress_messages.clone(),
        }));

        let result = tool
            .call(
                serde_json::json!({ "prompt": "inspect parser behavior" }),
                &ctx,
            )
            .await;

        assert!(!result.is_error());
        let messages = progress_messages.lock().unwrap();
        assert!(
            messages
                .iter()
                .any(|message| message == "[agent-tool] Started: inspect parser behavior")
        );
        assert!(
            messages
                .iter()
                .any(|message| message == "[agent-tool] Completed: inspect parser behavior")
        );
    }

    #[tokio::test]
    async fn call_relays_sub_agent_permission_prompt_to_parent_channel() {
        let runtime = AgentRuntime::new(
            Arc::new(PermissionToolProvider {
                calls: AtomicUsize::new(0),
            }),
            "model".to_string(),
        );
        let tool = AgentTool::new(runtime);
        let (permission_tx, mut permission_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut ctx = tool_context();
        ctx.permission_tx = Some(permission_tx);

        let call_fut = tool.call(serde_json::json!({ "prompt": "edit a file" }), &ctx);
        let answer_fut = async {
            let prompt = permission_rx
                .recv()
                .await
                .expect("sub-agent permission prompt");
            assert_eq!(prompt.tool_name, "Edit");
            assert_eq!(prompt.description, "Allow sub-agent to execute Edit?");
            assert!(prompt.input_summary.starts_with("Sub-agent request:"));
            prompt
                .response_tx
                .send(code_cli_tools::PermissionAnswer::Deny)
                .expect("permission answer accepted");
        };

        let (result, _) = tokio::join!(call_fut, answer_fut);

        assert!(!result.is_error());
        assert!(result.content().contains("Permission denied by user."));
        assert!(result.content().contains("finished"));
    }
}
