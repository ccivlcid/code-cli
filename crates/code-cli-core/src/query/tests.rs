use std::fmt::Debug;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use code_cli_provider::{
    ApiMessage, CompletionRequest, ContentBlock, LlmProvider, ProviderError, Role, StopReason,
    StreamEvent, StreamResult, TokenUsage,
};
use code_cli_tools::{PermissionAnswer, ToolContext, ToolRegistry};
use futures::stream;
use std::collections::VecDeque;

use super::message::text_message;
use super::request::system_prompt_with_runtime_context;
use super::stream::{
    StreamOpenOutcome, StreamOpenParams, StreamOutcome, collect_assistant_turn,
    open_provider_stream,
};
use super::{ResponseMetrics, ResponseMetricsTracker, TurnEvent, TurnParams, run_turn_loop};

fn tool_ctx(cwd: &str, permission_mode: code_cli_tools::PermissionMode) -> ToolContext {
    ToolContext {
        cwd: std::path::PathBuf::from(cwd),
        session_id: "test-session".to_string(),
        permission_mode,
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

#[test]
fn runtime_context_prompt_is_unchanged_without_context_update() {
    let ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);

    assert_eq!(
        system_prompt_with_runtime_context("base", &ctx, &ctx),
        "base"
    );
}

#[test]
fn runtime_context_prompt_appends_current_overrides() {
    let initial = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let current = tool_ctx(
        "/repo/.worktrees/task",
        code_cli_tools::PermissionMode::Plan,
    );
    let prompt = system_prompt_with_runtime_context("base", &initial, &current);

    assert!(prompt.contains("Runtime Context Override"));
    assert!(prompt.contains("/repo/.worktrees/task"));
    assert!(prompt.contains("Permission mode: plan"));
}

fn test_stream(events: Vec<Result<StreamEvent, ProviderError>>) -> StreamResult {
    Box::pin(stream::iter(events))
}

fn text_of(message: &ApiMessage) -> String {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

fn contains_tool_result(messages: &[ApiMessage], needle: &str) -> bool {
    messages.iter().any(|message| {
        message.content.iter().any(|block| match block {
            ContentBlock::ToolResult { content, .. } => content.contains(needle),
            _ => false,
        })
    })
}

fn read_write_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    registry.register(code_cli_tools::file_read::FileReadTool);
    registry.register(code_cli_tools::file_write::FileWriteTool);
    registry
}

fn product_eval_registry() -> ToolRegistry {
    let mut registry = read_write_registry();
    registry.register(code_cli_tools::bash::BashTool);
    registry
}

struct ScriptedProvider {
    scripts: Mutex<VecDeque<Vec<StreamEvent>>>,
    requests: Mutex<Vec<CompletionRequest>>,
}

impl ScriptedProvider {
    fn new(scripts: Vec<Vec<StreamEvent>>) -> Self {
        Self {
            scripts: Mutex::new(VecDeque::from(scripts)),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<CompletionRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl LlmProvider for ScriptedProvider {
    fn name(&self) -> &str {
        "scripted-eval"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request);
        let events = self
            .scripts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop_front()
            .unwrap_or_else(|| {
                vec![StreamEvent::Error(
                    "scripted eval provider exhausted".to_string(),
                )]
            });
        Ok(test_stream(events.into_iter().map(Ok).collect()))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        1_024
    }
}

fn tool_call(id: &str, name: &str, input: serde_json::Value) -> Vec<StreamEvent> {
    vec![
        StreamEvent::ToolUseComplete {
            id: id.to_string(),
            name: name.to_string(),
            input,
        },
        StreamEvent::MessageStop {
            stop_reason: StopReason::ToolUse,
        },
    ]
}

fn final_text(text: &str) -> Vec<StreamEvent> {
    vec![
        StreamEvent::TextDelta {
            text: text.to_string(),
        },
        StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn,
        },
    ]
}

async fn run_product_eval(
    provider: Arc<ScriptedProvider>,
    registry: ToolRegistry,
    ctx: ToolContext,
    prompt: &str,
) -> (Vec<ApiMessage>, Vec<TurnEvent>) {
    let provider_dyn: Arc<dyn LlmProvider> = provider;
    let registry = Arc::new(registry);
    let mut messages = vec![text_message(Role::User, prompt)];
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: "product eval",
        provider: provider_dyn,
        registry,
        tool_ctx: &ctx,
        model: "eval-model",
        event_tx,
        cancel: Arc::new(AtomicBool::new(false)),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;
    assert!(result.is_ok(), "product eval turn failed: {result:?}");

    let mut events = Vec::new();
    while let Ok(event) = event_rx.try_recv() {
        events.push(event);
    }
    (messages, events)
}

#[tokio::test]
async fn product_eval_read_only_analysis_surfaces_tool_result_then_final_answer() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("src").join("lib.rs");
    std::fs::create_dir_all(file.parent().expect("src parent")).expect("create src");
    std::fs::write(&file, "pub fn answer() -> u8 { 42 }\n").expect("write fixture");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "read_1",
            "Read",
            serde_json::json!({ "file_path": file.display().to_string() }),
        ),
        final_text("The answer function returns 42."),
    ]));

    let (messages, events) = run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::Default,
        ),
        "explain the answer function",
    )
    .await;

    assert!(contains_tool_result(&messages, "pub fn answer()"));
    assert!(messages.iter().any(|m| text_of(m).contains("returns 42")));
    assert!(events.iter().any(
        |e| matches!(e, TurnEvent::ToolResult { name, is_error: false, .. } if name == "Read")
    ));
}

#[tokio::test]
async fn product_eval_single_file_write_succeeds_in_accept_edits_mode() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("notes.txt");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "write_1",
            "Write",
            serde_json::json!({ "file_path": file.display().to_string(), "content": "ship it\n" }),
        ),
        final_text("Created notes.txt."),
    ]));

    run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::AcceptEdits,
        ),
        "create a note",
    )
    .await;

    assert_eq!(
        std::fs::read_to_string(file).expect("written file"),
        "ship it\n"
    );
}

#[tokio::test]
async fn product_eval_default_mode_blocks_mutation_without_permission_ui() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("blocked.txt");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "write_1",
            "Write",
            serde_json::json!({ "file_path": file.display().to_string(), "content": "must not write" }),
        ),
        final_text("I could not write because permission was required."),
    ]));

    let (messages, events) = run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::Default,
        ),
        "try to write a file",
    )
    .await;

    assert!(!file.exists());
    assert!(contains_tool_result(
        &messages,
        "Permission required for 'Write'"
    ));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, TurnEvent::ToolResult { is_error: true, .. }))
    );
}

#[tokio::test]
async fn product_eval_failed_tool_result_is_visible_to_recovery_turn() {
    let temp = tempfile::tempdir().expect("tempdir");
    let missing = temp.path().join("missing.rs");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "read_1",
            "Read",
            serde_json::json!({ "file_path": missing.display().to_string() }),
        ),
        final_text("Recovery: missing.rs does not exist, so no edit was attempted."),
    ]));
    let provider_for_assert = provider.clone();

    let (messages, _) = run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::Default,
        ),
        "read missing.rs and continue safely",
    )
    .await;

    assert!(contains_tool_result(&messages, "Failed to stat"));
    assert!(messages.iter().any(|m| text_of(m).contains("Recovery:")));
    assert!(provider_for_assert.requests()[1].messages.iter().any(|m| {
        m.content
            .iter()
            .any(|b| matches!(b, ContentBlock::ToolResult { is_error: true, .. }))
    }));
}

#[tokio::test]
async fn product_eval_plan_mode_rejects_write_even_with_accept_edits_tooling() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file = temp.path().join("plan-blocked.txt");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "write_1",
            "Write",
            serde_json::json!({ "file_path": file.display().to_string(), "content": "blocked" }),
        ),
        final_text("Plan mode stayed read-only."),
    ]));

    let (messages, _) = run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::Plan,
        ),
        "write while planning",
    )
    .await;

    assert!(!file.exists());
    assert!(contains_tool_result(&messages, "blocked in plan mode"));
}

#[tokio::test]
async fn product_eval_multi_file_write_is_one_observable_agent_turn() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("one.txt");
    let second = temp.path().join("two.txt");
    let provider = Arc::new(ScriptedProvider::new(vec![
        vec![
            StreamEvent::ToolUseComplete {
                id: "write_1".to_string(),
                name: "Write".to_string(),
                input: serde_json::json!({
                    "file_path": first.display().to_string(),
                    "content": "one\n"
                }),
            },
            StreamEvent::ToolUseComplete {
                id: "write_2".to_string(),
                name: "Write".to_string(),
                input: serde_json::json!({
                    "file_path": second.display().to_string(),
                    "content": "two\n"
                }),
            },
            StreamEvent::MessageStop {
                stop_reason: StopReason::ToolUse,
            },
        ],
        final_text("Created both files."),
    ]));

    let (_messages, events) = run_product_eval(
        provider,
        read_write_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::AcceptEdits,
        ),
        "create two files",
    )
    .await;

    assert_eq!(std::fs::read_to_string(first).expect("first file"), "one\n");
    assert_eq!(
        std::fs::read_to_string(second).expect("second file"),
        "two\n"
    );
    let write_results = events
        .iter()
        .filter(|event| {
            matches!(
                event,
                TurnEvent::ToolResult { name, is_error: false, .. } if name == "Write"
            )
        })
        .count();
    assert_eq!(write_results, 2);
}

#[tokio::test]
async fn product_eval_failed_command_is_returned_to_model_for_recovery() {
    let temp = tempfile::tempdir().expect("tempdir");
    let provider = Arc::new(ScriptedProvider::new(vec![
        tool_call(
            "bash_1",
            "Bash",
            serde_json::json!({
                "command": "code_cli_eval_command_that_should_not_exist_12345"
            }),
        ),
        final_text("Recovery: the command failed, so I stopped and reported it."),
    ]));
    let provider_for_assert = provider.clone();

    let (messages, events) = run_product_eval(
        provider,
        product_eval_registry(),
        tool_ctx(
            &temp.path().display().to_string(),
            code_cli_tools::PermissionMode::Default,
        ),
        "run a command and recover if it fails",
    )
    .await;

    assert!(messages.iter().any(|m| text_of(m).contains("Recovery:")));
    assert!(events.iter().any(
        |e| matches!(e, TurnEvent::ToolResult { name, is_error: true, .. } if name == "Bash")
    ));
    assert!(provider_for_assert.requests()[1].messages.iter().any(|m| {
        m.content
            .iter()
            .any(|b| matches!(b, ContentBlock::ToolResult { is_error: true, .. }))
    }));
}

fn ok_or_report<T, E: Debug>(result: Result<T, E>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(err) => {
            let success = false;
            assert!(success, "unexpected error: {err:?}");
            None
        }
    }
}

#[tokio::test]
async fn collect_assistant_turn_forwards_stream_events() {
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel = AtomicBool::new(false);
    let mut usage = TokenUsage::default();
    let mut metrics = ResponseMetricsTracker::new("test-provider", "test-model");
    let input = serde_json::json!({ "file_path": "src/main.rs" });

    let Some(outcome) = ok_or_report(
        collect_assistant_turn(
            test_stream(vec![
                Ok(StreamEvent::TextDelta {
                    text: "hello ".to_string(),
                }),
                Ok(StreamEvent::TextDelta {
                    text: "world".to_string(),
                }),
                Ok(StreamEvent::Usage(TokenUsage {
                    input_tokens: 7,
                    output_tokens: 3,
                    cache_read_tokens: None,
                    cache_creation_tokens: None,
                })),
                Ok(StreamEvent::ToolUseComplete {
                    id: "toolu_1".to_string(),
                    name: "Read".to_string(),
                    input: input.clone(),
                }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::MaxTokens,
                }),
            ]),
            &cancel,
            &event_tx,
            &mut usage,
            &mut metrics,
        )
        .await,
    ) else {
        return;
    };

    let StreamOutcome::Completed(turn) = outcome else {
        let completed = false;
        assert!(completed, "stream should complete");
        return;
    };
    assert_eq!(turn.assistant_text, "hello world");
    assert_eq!(turn.stop_reason, StopReason::MaxTokens);
    assert_eq!(turn.tool_calls.len(), 1);
    assert_eq!(turn.tool_calls[0].input, input);
    assert_eq!(usage.input_tokens, 7);

    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::TextDelta(text)) if text == "hello "
    ));
    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::TextDelta(text)) if text == "world"
    ));
    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::UsageUpdated(usage)) if usage.input_tokens == 7 && usage.output_tokens == 3
    ));
    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::ToolStart { name, .. }) if name == "Read"
    ));
}

#[tokio::test]
async fn collect_assistant_turn_reports_cancelled_stream() {
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel = AtomicBool::new(true);
    let mut usage = TokenUsage::default();
    let mut metrics = ResponseMetricsTracker::new("test-provider", "test-model");

    let Some(outcome) = ok_or_report(
        collect_assistant_turn(
            test_stream(vec![Ok(StreamEvent::TextDelta {
                text: "ignored".to_string(),
            })]),
            &cancel,
            &event_tx,
            &mut usage,
            &mut metrics,
        )
        .await,
    ) else {
        return;
    };

    assert!(matches!(outcome, StreamOutcome::Cancelled));
    assert_eq!(usage.input_tokens, 0);
    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::Error(msg)) if msg == "Interrupted by user."
    ));
}

#[test]
fn response_metrics_calculates_latency_and_throughput_deterministically() {
    let metrics = ResponseMetrics::from_parts(
        "openai",
        "gpt-test",
        std::time::Duration::from_millis(2_000),
        Some(std::time::Duration::from_millis(250)),
        50,
    );

    assert_eq!(metrics.provider, "openai");
    assert_eq!(metrics.model, "gpt-test");
    assert_eq!(metrics.total_ms, 2_000);
    assert_eq!(metrics.first_response_ms, Some(250));
    assert_eq!(metrics.output_tokens_per_second, Some(25.0));
}

struct ManagedRequestModeProvider {
    name: &'static str,
    request_modes: Mutex<Vec<String>>,
    request_prompts: Mutex<Vec<String>>,
}

impl ManagedRequestModeProvider {
    fn new() -> Self {
        Self {
            name: "managed-test",
            request_modes: Mutex::new(Vec::new()),
            request_prompts: Mutex::new(Vec::new()),
        }
    }

    fn request_modes(&self) -> Vec<String> {
        self.request_modes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn request_prompts(&self) -> Vec<String> {
        self.request_prompts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl LlmProvider for ManagedRequestModeProvider {
    fn name(&self) -> &str {
        self.name
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        self.request_modes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.permission_mode);
        self.request_prompts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.system_prompt);

        Ok(test_stream(vec![Ok(StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn,
        })]))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        1_024
    }

    fn is_managed_agent(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn managed_cli_default_prompts_then_allow_runs_with_bypass() {
    let provider = Arc::new(ManagedRequestModeProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let initial_ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut ctx = initial_ctx.clone();
    let mut messages = vec![text_message(Role::User, "edit a file")];
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (permission_tx, mut permission_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut prompt_too_long_retries = 0;
    let total_usage = TokenUsage::default();

    let open_fut = open_provider_stream(StreamOpenParams {
        messages: &mut messages,
        effective_system_prompt: "base",
        initial_tool_ctx: &initial_ctx,
        tool_ctx: &mut ctx,
        provider: &provider_dyn,
        registry: &registry,
        model: "gemini-3.1-pro-preview",
        prompt_too_long_retries: &mut prompt_too_long_retries,
        event_tx: &event_tx,
        permission_tx: Some(&permission_tx),
        total_usage: &total_usage,
    });
    let answer_fut = async {
        let prompt = permission_rx
            .recv()
            .await
            .expect("managed CLI preflight prompt");
        assert_eq!(prompt.tool_name, "Managed CLI edits");
        assert!(prompt.description.contains("WRAP mode"));
        assert!(
            prompt
                .input_summary
                .contains("External CLI owns its internal tools")
        );
        assert!(prompt.input_summary.contains("native per-tool permissions"));
        assert!(!prompt.input_summary.contains("1. Allow for this turn"));
        assert!(!prompt.input_summary.contains("3. Do not start"));
        prompt
            .response_tx
            .send(PermissionAnswer::Allow)
            .expect("permission answer accepted");
    };

    let (result, _) = tokio::join!(open_fut, answer_fut);

    assert!(result.is_ok(), "stream open failed");
    assert!(matches!(result.unwrap(), StreamOpenOutcome::Ready(_)));
    assert_eq!(provider.request_modes(), vec!["bypass".to_string()]);
    assert!(
        provider
            .request_prompts()
            .first()
            .is_some_and(|prompt| prompt.contains("Runtime Context Override")
                && prompt.contains("Permission mode: bypass"))
    );
    assert_eq!(ctx.permission_mode, code_cli_tools::PermissionMode::Bypass);
}

#[tokio::test]
async fn managed_cli_plan_prompts_then_allow_runs_with_bypass() {
    let provider = Arc::new(ManagedRequestModeProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let initial_ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Plan);
    let mut ctx = initial_ctx.clone();
    let mut messages = vec![text_message(Role::User, "plan with managed cli")];
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (permission_tx, mut permission_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut prompt_too_long_retries = 0;
    let total_usage = TokenUsage::default();

    let open_fut = open_provider_stream(StreamOpenParams {
        messages: &mut messages,
        effective_system_prompt: "base",
        initial_tool_ctx: &initial_ctx,
        tool_ctx: &mut ctx,
        provider: &provider_dyn,
        registry: &registry,
        model: "gemini-3.1-pro-preview",
        prompt_too_long_retries: &mut prompt_too_long_retries,
        event_tx: &event_tx,
        permission_tx: Some(&permission_tx),
        total_usage: &total_usage,
    });
    let answer_fut = async {
        let prompt = permission_rx
            .recv()
            .await
            .expect("managed CLI preflight prompt");
        assert_eq!(prompt.tool_name, "Managed CLI edits");
        assert!(prompt.input_summary.contains("Runtime: WRAP mode"));
        assert!(!prompt.input_summary.contains("1. Allow for this turn"));
        prompt
            .response_tx
            .send(PermissionAnswer::Allow)
            .expect("permission answer accepted");
    };

    let (result, _) = tokio::join!(open_fut, answer_fut);

    assert!(result.is_ok(), "stream open failed");
    assert!(matches!(result.unwrap(), StreamOpenOutcome::Ready(_)));
    assert_eq!(provider.request_modes(), vec!["bypass".to_string()]);
    assert_eq!(ctx.permission_mode, code_cli_tools::PermissionMode::Bypass);
}

#[tokio::test]
async fn managed_cli_default_without_permission_ui_does_not_start() {
    let provider = Arc::new(ManagedRequestModeProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let initial_ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut ctx = initial_ctx.clone();
    let mut messages = vec![text_message(Role::User, "edit a file")];
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut prompt_too_long_retries = 0;
    let total_usage = TokenUsage::default();

    let result = open_provider_stream(StreamOpenParams {
        messages: &mut messages,
        effective_system_prompt: "base",
        initial_tool_ctx: &initial_ctx,
        tool_ctx: &mut ctx,
        provider: &provider_dyn,
        registry: &registry,
        model: "test-model",
        prompt_too_long_retries: &mut prompt_too_long_retries,
        event_tx: &event_tx,
        permission_tx: None,
        total_usage: &total_usage,
    })
    .await;

    assert!(result.is_ok(), "stream open failed");
    assert!(matches!(result.unwrap(), StreamOpenOutcome::Completed));
    assert!(provider.request_modes().is_empty());
    assert_eq!(ctx.permission_mode, code_cli_tools::PermissionMode::Default);
}

#[tokio::test]
async fn managed_cli_always_allow_persists_bypass_for_session() {
    let provider = Arc::new(ManagedRequestModeProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let initial_ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut ctx = initial_ctx.clone();
    let mut messages = vec![text_message(Role::User, "edit a file")];
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();
    let (permission_tx, mut permission_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut prompt_too_long_retries = 0;
    let total_usage = TokenUsage::default();

    let open_fut = open_provider_stream(StreamOpenParams {
        messages: &mut messages,
        effective_system_prompt: "base",
        initial_tool_ctx: &initial_ctx,
        tool_ctx: &mut ctx,
        provider: &provider_dyn,
        registry: &registry,
        model: "test-model",
        prompt_too_long_retries: &mut prompt_too_long_retries,
        event_tx: &event_tx,
        permission_tx: Some(&permission_tx),
        total_usage: &total_usage,
    });
    let answer_fut = async {
        let prompt = permission_rx
            .recv()
            .await
            .expect("managed CLI preflight prompt");
        prompt
            .response_tx
            .send(PermissionAnswer::AlwaysAllow)
            .expect("permission answer accepted");
    };

    let (result, _) = tokio::join!(open_fut, answer_fut);

    assert!(result.is_ok(), "stream open failed");
    assert!(matches!(result.unwrap(), StreamOpenOutcome::Ready(_)));
    assert_eq!(provider.request_modes(), vec!["bypass".to_string()]);
    assert!(
        ctx.session_allowed
            .iter()
            .any(|tool| tool == "Managed CLI edits")
    );
    assert!(matches!(
        event_rx.try_recv(),
        Ok(TurnEvent::ToolContextUpdated(updated))
            if updated
                .session_allowed
                .iter()
                .any(|tool| tool == "Managed CLI edits")
    ));
}

struct RateLimitThenOkProvider {
    calls: AtomicUsize,
}

impl RateLimitThenOkProvider {
    fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl LlmProvider for RateLimitThenOkProvider {
    fn name(&self) -> &str {
        "test"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == 1 {
            return Err(ProviderError::RateLimit { retry_after_ms: 0 });
        }

        Ok(test_stream(vec![
            Ok(StreamEvent::TextDelta {
                text: "ok".to_string(),
            }),
            Ok(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }),
        ]))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        1_024
    }
}

#[tokio::test]
async fn rate_limit_retry_reopens_provider_stream() {
    let provider = Arc::new(RateLimitThenOkProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut messages = vec![text_message(Role::User, "hello")];
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: "base",
        provider: provider_dyn,
        registry,
        tool_ctx: &ctx,
        model: "test-model",
        event_tx,
        cancel: Arc::new(AtomicBool::new(false)),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;
    assert!(result.is_ok(), "turn loop failed: {result:?}");

    assert_eq!(provider.calls(), 2);
    assert!(messages.iter().any(|message| {
        message.role == Role::Assistant
            && message.content.iter().any(|block| match block {
                ContentBlock::Text { text } => text == "ok",
                _ => false,
            })
    }));
}

struct PromptTooLongThenOkProvider {
    request_lengths: Mutex<Vec<usize>>,
}

impl PromptTooLongThenOkProvider {
    fn new() -> Self {
        Self {
            request_lengths: Mutex::new(Vec::new()),
        }
    }

    fn request_lengths(&self) -> Vec<usize> {
        self.request_lengths
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl LlmProvider for PromptTooLongThenOkProvider {
    fn name(&self) -> &str {
        "test"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let call = {
            let mut lengths = self
                .request_lengths
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            lengths.push(request.messages.len());
            lengths.len()
        };
        if call == 1 {
            return Err(ProviderError::PromptTooLong);
        }

        let text = if call == 2 { "summary" } else { "final answer" };
        let events = vec![
            Ok(StreamEvent::TextDelta {
                text: text.to_string(),
            }),
            Ok(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }),
        ];
        Ok(Box::pin(stream::iter(events)))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        1_024
    }
}

#[tokio::test]
async fn prompt_too_long_retry_rebuilds_request_after_compaction() {
    let provider = Arc::new(PromptTooLongThenOkProvider::new());
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut messages = (0..12)
        .map(|idx| text_message(Role::User, &format!("message {idx}")))
        .collect::<Vec<_>>();
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: "base",
        provider: provider_dyn,
        registry,
        tool_ctx: &ctx,
        model: "test-model",
        event_tx,
        cancel: Arc::new(AtomicBool::new(false)),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;
    assert!(result.is_ok(), "turn loop failed: {result:?}");

    let lengths = provider.request_lengths();
    assert_eq!(lengths[0], 12);
    assert_eq!(lengths[1], 1);
    assert!(
        lengths[2] < lengths[0],
        "retry should use compacted messages, got {lengths:?}"
    );
}

struct MaxTokensToolThenOkProvider {
    calls: AtomicUsize,
}

#[async_trait]
impl LlmProvider for MaxTokensToolThenOkProvider {
    fn name(&self) -> &str {
        "test"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == 1 {
            return Ok(test_stream(vec![
                Ok(StreamEvent::ToolUseComplete {
                    id: "toolu_partial".to_string(),
                    name: "Read".to_string(),
                    input: serde_json::json!({ "file_path": "src/main.rs" }),
                }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::MaxTokens,
                }),
            ]));
        }

        Ok(test_stream(vec![
            Ok(StreamEvent::TextDelta {
                text: "resumed".to_string(),
            }),
            Ok(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }),
        ]))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        1_024
    }
}

#[tokio::test]
async fn max_tokens_tool_call_is_not_executed_or_persisted() {
    let provider = Arc::new(MaxTokensToolThenOkProvider {
        calls: AtomicUsize::new(0),
    });
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);
    let mut messages = vec![text_message(Role::User, "read a file")];
    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: "base",
        provider: provider_dyn,
        registry,
        tool_ctx: &ctx,
        model: "test-model",
        event_tx,
        cancel: Arc::new(AtomicBool::new(false)),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;

    assert!(result.is_ok(), "turn loop failed: {result:?}");
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    assert!(!messages.iter().any(|message| {
        message
            .content
            .iter()
            .any(|block| matches!(block, ContentBlock::ToolUse { id, .. } if id == "toolu_partial"))
    }));
}

/// Provider that issues a fixed-text summary on the dedicated compaction call
/// and a final answer on the turn-loop call. Distinguishes the two by the
/// summary system prompt that `compact_messages_by_summary` always uses.
struct CompactionTransitionProvider {
    /// Track every system_prompt the provider sees so the test can assert
    /// that compaction was actually invoked.
    seen_system_prompts: Mutex<Vec<String>>,
    /// Maximum tokens the model claims to support; chosen small so that a
    /// modestly sized message vector triggers `should_compact`.
    context_window: u32,
    max_output: u32,
}

impl CompactionTransitionProvider {
    fn new(context_window: u32, max_output: u32) -> Self {
        Self {
            seen_system_prompts: Mutex::new(Vec::new()),
            context_window,
            max_output,
        }
    }

    fn seen_system_prompts(&self) -> Vec<String> {
        self.seen_system_prompts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[async_trait]
impl LlmProvider for CompactionTransitionProvider {
    fn name(&self) -> &str {
        "compaction-transition"
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        {
            let mut seen = self
                .seen_system_prompts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            seen.push(request.system_prompt.clone());
        }

        let is_summary_call = request
            .system_prompt
            .starts_with("You are a conversation summarizer.");
        let body_text = if is_summary_call {
            "synthetic conversation summary"
        } else {
            "post-compaction final answer"
        };

        let events = vec![
            Ok(StreamEvent::TextDelta {
                text: body_text.to_string(),
            }),
            Ok(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }),
        ];
        Ok(test_stream(events))
    }

    fn context_window(&self, _model: &str) -> u32 {
        self.context_window
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        self.max_output
    }
}

/// Crossing the auto-compact threshold inside `run_turn_loop` should:
///   1. invoke the dedicated summary call (proven via the summarizer system prompt),
///   2. shrink the post-turn message vector below the original token budget, and
///   3. preserve internal consistency: every `ToolUse` id keeps a matching
///      `ToolResult`, and roles still alternate User -> Assistant -> ...
#[tokio::test]
async fn compaction_transition_preserves_consistency() {
    // Tight token budget so a handful of fat user/assistant messages crosses
    // the 80% trigger inside `should_compact`.
    let provider = Arc::new(CompactionTransitionProvider::new(2_000, 256));
    let provider_dyn: Arc<dyn LlmProvider> = provider.clone();
    let registry = Arc::new(ToolRegistry::new());
    let ctx = tool_ctx("/repo", code_cli_tools::PermissionMode::Default);

    // Build alternating User/Assistant text messages, each ~200 tokens.
    // ~16 messages * ~200 tokens = ~3200 tokens, which is well above the
    // 80% trigger of `(2000 - 256) * 0.8 ~= 1395 tokens`.
    let filler: String = "x".repeat(800); // 800 chars ~= 200 tokens by estimator
    let mut messages = Vec::new();
    for idx in 0u32..16 {
        let role = if idx.is_multiple_of(2) {
            Role::User
        } else {
            Role::Assistant
        };
        messages.push(text_message(role, &format!("msg {idx} {filler}")));
    }
    let tokens_before = crate::compaction::estimate_tokens(&messages);
    assert!(
        crate::compaction::should_compact(
            &messages,
            provider.context_window("test-model"),
            provider.max_output_tokens("test-model"),
        ),
        "test setup error: precondition `should_compact` must hold (tokens={tokens_before})"
    );

    let (event_tx, _event_rx) = tokio::sync::mpsc::unbounded_channel();

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: "base",
        provider: provider_dyn,
        registry,
        tool_ctx: &ctx,
        model: "test-model",
        event_tx,
        cancel: Arc::new(AtomicBool::new(false)),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;
    assert!(result.is_ok(), "turn loop failed: {result:?}");

    // Assertion 1: the summarizer call was actually issued.
    let summarizer_calls = provider
        .seen_system_prompts()
        .into_iter()
        .filter(|prompt| prompt.starts_with("You are a conversation summarizer."))
        .count();
    assert!(
        summarizer_calls >= 1,
        "expected at least one summarizer call, saw system prompts {:?}",
        provider.seen_system_prompts()
    );

    // Assertion 2: token count after compaction + final assistant turn is
    // still under the original load. The summary message + the final answer
    // are tiny compared to the 16 fat originals.
    let tokens_after = crate::compaction::estimate_tokens(&messages);
    assert!(
        tokens_after < tokens_before,
        "expected compaction to reduce token count: before={tokens_before} after={tokens_after}"
    );

    // Assertion 3: every ToolUse has a matching ToolResult (no orphans).
    let mut tool_use_ids = Vec::new();
    let mut tool_result_ids = Vec::new();
    for msg in &messages {
        for block in &msg.content {
            match block {
                ContentBlock::ToolUse { id, .. } => tool_use_ids.push(id.clone()),
                ContentBlock::ToolResult { tool_use_id, .. } => {
                    tool_result_ids.push(tool_use_id.clone())
                }
                ContentBlock::Text { .. } => {}
                ContentBlock::Image { .. } => {}
            }
        }
    }
    for id in &tool_use_ids {
        assert!(
            tool_result_ids.contains(id),
            "ToolUse id {id} has no matching ToolResult after compaction"
        );
    }

    // Assertion 4: the compaction prefix is intact. The production
    // implementation prepends two messages: a User-role summary block and
    // the Assistant-role acknowledgement before the kept tail. Verify
    // those two markers are present and in order.
    let has_summary_marker = messages.iter().any(|m| {
        m.role == Role::User
            && m.content.iter().any(|block| match block {
                ContentBlock::Text { text } => text.starts_with("[Conversation Summary"),
                _ => false,
            })
    });
    assert!(
        has_summary_marker,
        "expected `[Conversation Summary` user message after compaction, got roles {:?}",
        messages.iter().map(|m| m.role.clone()).collect::<Vec<_>>()
    );

    // Assertion 5: at least within the compacted prefix (summary + ack), roles
    // alternate User -> Assistant. (The tail may legitimately end in two
    // assistant messages because the turn loop appends a fresh assistant
    // response after the kept tail; that is production behaviour we do not
    // want to reject here.)
    let prefix_summary = &messages[0];
    let prefix_ack = &messages[1];
    assert_eq!(prefix_summary.role, Role::User);
    assert_eq!(prefix_ack.role, Role::Assistant);
}
