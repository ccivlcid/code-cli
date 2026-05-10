use super::helpers::remove_cancelled_user_only_turn;
use super::*;
use crate::config::AppConfig;
use crate::query::TurnEvent;
use crate::session::Session;
use code_cli_provider::{
    ApiMessage, CompletionRequest, ContentBlock, LlmProvider, ProviderError, Role, StopReason,
    StreamEvent, StreamResult,
};
use code_cli_tools::ToolRegistry;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

struct MockProvider;

#[async_trait::async_trait]
impl LlmProvider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        Ok(Box::pin(futures::stream::empty()))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct ManagedMockProvider;

#[async_trait::async_trait]
impl LlmProvider for ManagedMockProvider {
    fn name(&self) -> &str {
        "managed-mock"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        Ok(Box::pin(futures::stream::empty()))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }

    fn is_managed_agent(&self) -> bool {
        true
    }
}

struct GeminiManagedMockProvider;

#[async_trait::async_trait]
impl LlmProvider for GeminiManagedMockProvider {
    fn name(&self) -> &str {
        "gemini"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        Ok(Box::pin(futures::stream::empty()))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }

    fn is_managed_agent(&self) -> bool {
        true
    }
}

struct DelayFirstTurnProvider;

#[async_trait::async_trait]
impl LlmProvider for DelayFirstTurnProvider {
    fn name(&self) -> &str {
        "delay-first"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        if request.messages.len() == 1 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Ok(Box::pin(futures::stream::empty()))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct CountingManagedProvider {
    calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl LlmProvider for CountingManagedProvider {
    fn name(&self) -> &str {
        "counting-managed"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Box::pin(futures::stream::iter(
            vec![StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }]
            .into_iter()
            .map(Ok),
        )))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }

    fn is_managed_agent(&self) -> bool {
        true
    }
}

impl CountingManagedProvider {
    fn new() -> (Self, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        (
            Self {
                calls: calls.clone(),
            },
            calls,
        )
    }
}

struct ScriptedSubmitProvider {
    scripts: Mutex<VecDeque<Vec<StreamEvent>>>,
}

impl ScriptedSubmitProvider {
    fn new(scripts: Vec<Vec<StreamEvent>>) -> Self {
        Self {
            scripts: Mutex::new(VecDeque::from(scripts)),
        }
    }
}

#[async_trait::async_trait]
impl LlmProvider for ScriptedSubmitProvider {
    fn name(&self) -> &str {
        "scripted-submit"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let events = self
            .scripts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop_front()
            .unwrap_or_else(|| {
                vec![StreamEvent::Error(
                    "scripted submit provider exhausted".to_string(),
                )]
            });
        Ok(Box::pin(futures::stream::iter(events.into_iter().map(Ok))))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct CaptureSubmitProvider {
    requests: Arc<Mutex<Vec<CompletionRequest>>>,
}

impl CaptureSubmitProvider {
    fn new() -> Self {
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn requests(&self) -> Arc<Mutex<Vec<CompletionRequest>>> {
        self.requests.clone()
    }
}

#[async_trait::async_trait]
impl LlmProvider for CaptureSubmitProvider {
    fn name(&self) -> &str {
        "capture-submit"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request);
        Ok(Box::pin(futures::stream::iter(
            vec![
                StreamEvent::TextDelta {
                    text: "done".to_string(),
                },
                StreamEvent::MessageStop {
                    stop_reason: StopReason::EndTurn,
                },
            ]
            .into_iter()
            .map(Ok),
        )))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

fn test_engine(cwd: std::path::PathBuf) -> Engine {
    Engine::new(
        Arc::new(MockProvider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        cwd,
    )
}

fn managed_test_engine(cwd: std::path::PathBuf) -> Engine {
    Engine::new(
        Arc::new(ManagedMockProvider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        cwd,
    )
}

fn gemini_managed_test_engine(cwd: std::path::PathBuf) -> Engine {
    Engine::new(
        Arc::new(GeminiManagedMockProvider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        cwd,
    )
}

fn user_message(text: &str) -> ApiMessage {
    ApiMessage {
        role: Role::User,
        content: vec![ContentBlock::Text {
            text: text.to_string(),
        }],
    }
}

fn assistant_message(text: &str) -> ApiMessage {
    ApiMessage {
        role: Role::Assistant,
        content: vec![ContentBlock::Text {
            text: text.to_string(),
        }],
    }
}

async fn drain_until_complete(rx: &mut tokio::sync::mpsc::UnboundedReceiver<TurnEvent>) {
    while let Some(event) = rx.recv().await {
        if matches!(event, TurnEvent::TurnComplete { .. }) {
            return;
        }
    }
}

async fn drain_until_closed(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await {
        events.push(event);
    }
    events
}

fn first_text(message: &ApiMessage) -> Option<&str> {
    message.content.iter().find_map(|block| match block {
        ContentBlock::Text { text } => Some(text.as_str()),
        _ => None,
    })
}

#[test]
fn cancelled_user_only_turn_is_removed() {
    let mut messages = vec![user_message("old"), user_message("new")];

    remove_cancelled_user_only_turn(&mut messages, 1);

    assert_eq!(messages.len(), 1);
    assert!(matches!(&messages[0].content[0], ContentBlock::Text { text } if text == "old"));
}

#[test]
fn cancelled_turn_with_assistant_content_is_preserved() {
    let mut messages = vec![
        user_message("old"),
        user_message("new"),
        assistant_message("partial"),
    ];

    remove_cancelled_user_only_turn(&mut messages, 1);

    assert_eq!(messages.len(), 3);
}

#[test]
fn rebuild_system_prompt_preserves_enrichment() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut engine = test_engine(temp.path().to_path_buf());
    let enrichment = "\n# Runtime Context\n- branch: audit-follow-up\n";

    engine.enrich_system_prompt(enrichment);
    engine.set_language("ko");

    assert!(engine.system_prompt.contains("- branch: audit-follow-up"));
}

#[test]
fn system_prompt_discourages_compound_shell_inspection() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());

    assert!(
        engine.system_prompt.contains(
            "use Glob for filenames, Grep for content search, and Read for file contents"
        )
    );
    assert!(
        engine
            .system_prompt
            .contains("Keep each shell command to one operation")
    );
    assert!(
        engine
            .system_prompt
            .contains("Do not combine pipes, redirection, command fallbacks")
    );
}

#[test]
fn system_prompt_defines_code_cli_skills_as_files_not_external_tools() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());

    assert!(
        engine
            .system_prompt
            .contains("code-cli skills are local markdown files")
    );
    assert!(
        engine
            .system_prompt
            .contains("Do not invoke external Skill tools")
    );
    assert!(!engine.system_prompt.contains("Use the Skill tool"));
}

#[test]
fn skill_catalog_warns_against_external_skill_tools() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut engine = test_engine(temp.path().to_path_buf());

    engine.set_skill_catalog(&[(
        "rust-quality".to_string(),
        "Run Rust quality checks".to_string(),
    )]);

    assert!(
        engine
            .system_prompt
            .contains("Do not invoke external Skill tools or Claude Code plugins")
    );
    assert!(
        engine
            .system_prompt
            .contains("code-cli skills are files under `.code-cli/skills/`")
    );
}

#[test]
fn system_prompt_defines_hooks_and_mcp_as_code_cli_configuration() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());

    assert!(
        engine
            .system_prompt
            .contains("code-cli hooks are configured by editing")
    );
    assert!(
        engine
            .system_prompt
            .contains("Do not invoke external hook tools")
    );
    assert!(
        engine
            .system_prompt
            .contains("code-cli MCP servers are configured in")
    );
    assert!(
        engine
            .system_prompt
            .contains("Do not invoke external MCP/plugin management tools")
    );
}

#[test]
fn api_provider_prompt_enables_code_cli_native_tool_runtime() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());

    let prompt = engine.build_prompt_with_context("use an MCP tool");

    assert!(prompt.contains("running through a code-cli API provider"));
    assert!(prompt.contains("Use the native code-cli tools supplied in this request"));
    assert!(
        prompt.contains("Registered MCP server tools are exposed through the code-cli tool list")
    );
    assert!(
        prompt.contains("code-cli executes tool calls, permission checks, hooks, and MCP calls")
    );
}

#[test]
fn managed_cli_prompt_separates_external_cli_from_code_cli_native_tools() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = managed_test_engine(temp.path().to_path_buf());

    let prompt = engine.build_prompt_with_context("use an MCP tool");

    assert!(prompt.contains("managed external CLI backend"));
    assert!(prompt.contains("does not receive code-cli's native tool registry"));
    assert!(prompt.contains(
        "code-cli still owns cwd, permission preflight, skills, hooks, and MCP configuration"
    ));
    assert!(
        prompt.contains(
            "edit the code-cli files directly instead of invoking external plugin managers"
        )
    );
    assert!(prompt.contains("coarse safety boundary, not a full code-cli-native sandbox"));
    assert!(prompt.contains("unless code-cli emitted the corresponding native tool event"));
}

#[tokio::test]
async fn concurrent_submits_preserve_both_user_turns() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = Engine::new(
        Arc::new(DelayFirstTurnProvider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        temp.path().to_path_buf(),
    );

    let (mut first_rx, _) = engine.submit("first");
    let (mut second_rx, _) = engine.submit("second");

    drain_until_complete(&mut first_rx).await;
    drain_until_complete(&mut second_rx).await;

    let messages = engine.messages_handle().lock().await.clone();
    let user_texts = messages.iter().filter_map(first_text).collect::<Vec<_>>();

    assert_eq!(user_texts, vec!["first", "second"]);
}

#[tokio::test]
async fn submit_with_history_keeps_internal_prompt_out_of_persistent_history() {
    let temp = tempfile::tempdir().expect("tempdir");
    let provider = CaptureSubmitProvider::new();
    let requests = provider.requests();
    let engine = Engine::new(
        Arc::new(provider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        temp.path().to_path_buf(),
    );
    let internal_prompt = "internal plan prompt ".repeat(400);
    let history_prompt = "Plan Pipeline plan-stage request:\nshort user task";

    let (mut rx, _) = engine.submit_with_content_and_history(
        vec![ContentBlock::Text {
            text: internal_prompt.clone(),
        }],
        vec![ContentBlock::Text {
            text: history_prompt.to_string(),
        }],
    );

    let _ = drain_until_closed(&mut rx).await;

    {
        let captured = requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(
            captured
                .first()
                .and_then(|request| request.messages.last())
                .and_then(first_text)
                .is_some_and(|text| text == internal_prompt)
        );
    }

    let messages = engine.messages_handle().lock().await.clone();
    let first_user = messages
        .iter()
        .find(|message| message.role == Role::User)
        .and_then(first_text)
        .expect("persisted user history");
    assert_eq!(first_user, history_prompt);
    assert!(!first_user.contains("internal plan prompt"));
}

#[tokio::test]
async fn managed_cli_submit_prompts_before_provider_starts() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (provider, calls) = CountingManagedProvider::new();
    let engine = Engine::new(
        Arc::new(provider),
        Arc::new(ToolRegistry::new()),
        &AppConfig::default(),
        temp.path().to_path_buf(),
    );

    let (mut rx, mut permission_rx) = engine.submit("run managed provider");
    let prompt = tokio::time::timeout(Duration::from_secs(2), permission_rx.recv())
        .await
        .expect("permission prompt should arrive promptly")
        .expect("permission channel should stay open");

    assert_eq!(prompt.tool_name, crate::query::MANAGED_CLI_EDITS_PERMISSION);
    assert!(prompt.description.contains("WRAP mode"));
    assert!(
        prompt
            .input_summary
            .contains("External CLI owns its internal tools")
    );
    assert!(prompt.input_summary.contains("native per-tool permissions"));
    assert!(!prompt.input_summary.contains("1. Allow for this turn"));
    assert!(!prompt.input_summary.contains("3. Do not start"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    prompt
        .response_tx
        .send(code_cli_tools::PermissionAnswer::Allow)
        .expect("send permission answer");
    let _ = drain_until_closed(&mut rx).await;

    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn submit_surfaces_verify_outcome_after_file_mutation() {
    let temp = tempfile::tempdir().expect("tempdir");
    let code_cli_dir = temp.path().join(".code-cli");
    std::fs::create_dir_all(&code_cli_dir).expect("create project config dir");
    std::fs::write(
        code_cli_dir.join("project.toml"),
        "[verify]\ncommand = \"exit 1\"\non_failure = \"ask\"\nauto = true\nmax_iterations = 1\n",
    )
    .expect("write project config");

    let target = temp.path().join("verify-trigger.txt");
    let provider = Arc::new(ScriptedSubmitProvider::new(vec![
        vec![
            StreamEvent::ToolUseComplete {
                id: "write_1".to_string(),
                name: "Write".to_string(),
                input: serde_json::json!({
                    "file_path": target.display().to_string(),
                    "content": "changed\n"
                }),
            },
            StreamEvent::MessageStop {
                stop_reason: StopReason::ToolUse,
            },
        ],
        vec![
            StreamEvent::TextDelta {
                text: "wrote file".to_string(),
            },
            StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            },
        ],
    ]));
    let mut registry = ToolRegistry::new();
    registry.register(code_cli_tools::file_write::FileWriteTool);
    let engine = Engine::new(
        provider,
        Arc::new(registry),
        &AppConfig::default(),
        temp.path().to_path_buf(),
    );
    {
        let mut ctx = engine.tool_ctx.write().await;
        ctx.permission_mode = code_cli_tools::PermissionMode::AcceptEdits;
    }

    let (mut rx, _) = engine.submit("write a file and verify");
    let events = drain_until_closed(&mut rx).await;

    assert_eq!(
        std::fs::read_to_string(target).expect("written file"),
        "changed\n"
    );
    assert!(events.iter().any(|event| {
        matches!(
            event,
            TurnEvent::VerifyOutcome { command, outcome, .. }
                if command == "exit 1" && !outcome.success
        )
    }));
}

#[tokio::test]
async fn load_session_restores_safe_metadata_and_messages() {
    let original = tempfile::tempdir().expect("original cwd");
    let restored = tempfile::tempdir().expect("restored cwd");
    let mut engine = test_engine(original.path().to_path_buf());
    let mut session = Session::new(
        "session-123",
        "mock",
        "session-model",
        &restored.path().display().to_string(),
    );
    session.messages = vec![user_message("loaded")];

    let report = engine.load_session(&session).await;

    assert!(report.session_id_changed);
    assert!(report.cwd_changed);
    assert!(report.model_changed);
    assert_eq!(engine.model, "session-model");
    let ctx = engine.tool_ctx.read().await;
    assert_eq!(ctx.session_id, "session-123");
    assert_eq!(ctx.cwd, restored.path());
    drop(ctx);
    let messages = engine.messages_handle().lock().await.clone();
    assert_eq!(
        messages.iter().filter_map(first_text).collect::<Vec<_>>(),
        vec!["loaded"]
    );
}

#[tokio::test]
async fn load_session_reports_provider_mismatch_without_switching_model() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut engine = test_engine(temp.path().to_path_buf());
    let original_model = engine.model.clone();
    let session = Session::new(
        "session-456",
        "other-provider",
        "other-model",
        &temp.path().display().to_string(),
    );

    let report = engine.load_session(&session).await;

    assert_eq!(engine.model, original_model);
    assert_eq!(
        report.provider_mismatch,
        Some(("mock".to_string(), "other-provider".to_string()))
    );
    assert_eq!(
        report.model_mismatch,
        Some((original_model, "other-model".to_string()))
    );
}

#[tokio::test]
async fn try_context_usage_reports_retained_message_context() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut engine = test_engine(temp.path().to_path_buf());
    let mut session = Session::new("session-789", "mock", "session-model", "C:/repo");
    session.messages = vec![user_message("loaded context")];
    engine.load_session(&session).await;

    let (used, window) = engine.try_context_usage().expect("context usage");

    assert!(used > 0);
    assert_eq!(window, 64_000);
}

#[tokio::test]
async fn context_usage_breakdown_reports_provider_payload_boundary() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut session = Session::new("context-boundary", "mock", "session-model", "C:/repo");
    session.messages = vec![user_message("loaded context")];

    let mut native = test_engine(temp.path().to_path_buf());
    native.load_session(&session).await;
    let native_usage = native
        .try_context_usage_breakdown()
        .expect("native context usage");
    assert!(native_usage.system_prompt_sent);
    assert!(native_usage.native_tools_sent);
    assert!(native_usage.system_tokens > 0);
    assert!(native_usage.message_tokens > 0);

    let mut gemini = gemini_managed_test_engine(temp.path().to_path_buf());
    gemini.load_session(&session).await;
    let gemini_usage = gemini
        .try_context_usage_breakdown()
        .expect("gemini context usage");
    assert!(!gemini_usage.system_prompt_sent);
    assert!(!gemini_usage.native_tools_sent);
    assert_eq!(gemini_usage.system_tokens, 0);
    assert_eq!(gemini_usage.tool_tokens, 0);
    assert!(gemini_usage.message_tokens > 0);
}

#[tokio::test]
async fn clear_messages_resets_conversation_and_tool_context() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());
    engine
        .messages_handle()
        .lock()
        .await
        .push(user_message("old context"));
    let original_session_id = {
        let mut ctx = engine.tool_ctx.write().await;
        let original_session_id = ctx.session_id.clone();
        ctx.session_allowed.push("Bash".to_string());
        ctx.read_files.push(temp.path().join("src/lib.rs"));
        ctx.turn_id = Some("turn-1".to_string());
        original_session_id
    };

    engine.clear_messages().await;

    assert_eq!(engine.message_count().await, 0);
    let ctx = engine.tool_ctx.read().await;
    assert_ne!(ctx.session_id, original_session_id);
    assert!(ctx.session_allowed.is_empty());
    assert!(ctx.read_files.is_empty());
    assert!(ctx.turn_id.is_none());
}

// ── Graph auto-injection tests ───────────────────────────────────────────────

/// When kill-switch is OFF, the engine must report `graph_injection_enabled()
/// == false` and the prompt must contain neither `[Graph Context]` nor
/// `[Wiki Context]` (WikiGraph deleted; kill-switch now means "no injection").
///
/// Uses the test-only `set_graph_injection_enabled` setter to avoid env-var
/// mutation races between parallel tests.
#[test]
fn test_kill_switch_off_skips_graph_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let mut engine = test_engine(temp.path().to_path_buf());
    // Disable via the test-only setter — no env-var mutation, no race.
    engine.set_graph_injection_enabled(false);

    assert!(!engine.graph_injection_enabled());
    let prompt = engine.build_prompt_with_context("auth login session");
    assert!(
        !prompt.contains("[Graph Context]"),
        "kill-switch must suppress [Graph Context]"
    );
    assert!(
        !prompt.contains("[Wiki Context]"),
        "kill-switch must suppress [Wiki Context] (WikiGraph deleted)"
    );
}

/// When graph injection is enabled (default) and the graph OnceCell is not yet
/// resolved (cold turn), the engine emits nothing — zero filesystem I/O.
/// No [Graph Context] because graph isn't ready; no [Wiki Context] because
/// WikiGraph has been deleted.
#[test]
fn test_graph_not_ready_skips_injection() {
    let temp = tempfile::tempdir().expect("tempdir");
    // Wiki content dir exists — feeds code-cli-index::policy_parser on graph build,
    // but the legacy WikiGraph struct is gone; no cold-turn injection occurs.
    let wiki_dir = temp.path().join(".code-cli").join("wiki");
    std::fs::create_dir_all(&wiki_dir).expect("create wiki dir");
    std::fs::write(
        wiki_dir.join("auth-policy.md"),
        "---\ntags: [auth, session]\npriority: high\n---\nAuth policy body.\n",
    )
    .expect("write wiki file");

    // Default: graph injection enabled (no env override needed).
    let engine = test_engine(temp.path().to_path_buf());

    // The graph OnceCell is NOT resolved (no background build in sync test).
    assert!(engine.graph.try_get_ready().is_none());

    // Cold turn: must emit nothing — no filesystem I/O, no wiki fallback.
    let prompt = engine.build_prompt_with_context("auth login");
    assert!(
        !prompt.contains("[Graph Context]"),
        "cold turn must not emit [Graph Context]"
    );
    assert!(
        !prompt.contains("[Wiki Context]"),
        "cold turn must not emit [Wiki Context] (WikiGraph deleted)"
    );
}

/// When graph injection is enabled and the graph IS ready, the prompt must
/// contain `[Graph Context]` (not `[Wiki Context]`).
#[tokio::test]
async fn test_graph_ready_uses_graph_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    // Write a Rust source file so the graph has at least one code node.
    let src_dir = temp.path().join("src");
    std::fs::create_dir_all(&src_dir).expect("create src dir");
    std::fs::write(src_dir.join("lib.rs"), "pub fn authenticate() {}").expect("write lib.rs");

    let engine = test_engine(temp.path().to_path_buf());

    // Force-build the graph synchronously so try_get_ready() returns Some.
    engine.graph.ensure().await.expect("graph build");

    assert!(engine.graph.try_get_ready().is_some());
    let prompt = engine.build_prompt_with_context("authenticate login");
    // With a code node named `authenticate` matching the keyword, graph context appears.
    assert!(
        prompt.contains("[Graph Context]"),
        "hot path must emit [Graph Context]"
    );
    assert!(
        !prompt.contains("[Wiki Context]"),
        "hot path must not emit [Wiki Context]"
    );
}

/// When neither wiki nor graph has any matches, no context section appears.
#[test]
fn test_no_match_no_context_section() {
    let temp = tempfile::tempdir().expect("tempdir");
    let engine = test_engine(temp.path().to_path_buf());
    let prompt = engine.build_prompt_with_context("zzznomatch_xyzzy_totally_absent");
    assert!(!prompt.contains("[Graph Context]"));
    assert!(!prompt.contains("[Wiki Context]"));
}
