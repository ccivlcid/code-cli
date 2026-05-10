use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use code_cli_core::query::TurnEvent;
use code_cli_core::{AppConfig, Engine};
use code_cli_provider::{
    CompletionRequest, LlmProvider, ProviderError, StopReason, StreamEvent, StreamResult,
};
use code_cli_tools::{PermissionAnswer, PermissionMode, ToolRegistry};

struct ScriptedProvider {
    scripts: Mutex<VecDeque<Vec<StreamEvent>>>,
}

impl ScriptedProvider {
    fn new(scripts: Vec<Vec<StreamEvent>>) -> Self {
        Self {
            scripts: Mutex::new(VecDeque::from(scripts)),
        }
    }
}

#[async_trait]
impl LlmProvider for ScriptedProvider {
    fn name(&self) -> &str {
        "product-eval-scripted"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let events = self
            .scripts
            .lock()
            .expect("script lock")
            .pop_front()
            .unwrap_or_else(exhausted_script);
        Ok(Box::pin(futures::stream::iter(events.into_iter().map(Ok))))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

fn exhausted_script() -> Vec<StreamEvent> {
    vec![StreamEvent::Error(
        "product eval scripted provider exhausted".to_string(),
    )]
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

fn tool_turn(id: &str, name: &str, input: serde_json::Value) -> Vec<StreamEvent> {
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

fn registry_with_file_tools() -> Arc<ToolRegistry> {
    let mut registry = ToolRegistry::new();
    registry.register(code_cli_tools::file_read::FileReadTool);
    registry.register(code_cli_tools::file_edit::FileEditTool);
    registry.register(code_cli_tools::file_write::FileWriteTool);
    Arc::new(registry)
}

fn engine_with_scripts(cwd: &Path, scripts: Vec<Vec<StreamEvent>>) -> Engine {
    Engine::new(
        Arc::new(ScriptedProvider::new(scripts)),
        registry_with_file_tools(),
        &AppConfig::default(),
        cwd.to_path_buf(),
    )
}

async fn set_permission_mode(engine: &Engine, mode: PermissionMode) {
    let mut ctx = engine.tool_ctx.write().await;
    ctx.permission_mode = mode;
}

async fn drain_events(rx: &mut tokio::sync::mpsc::UnboundedReceiver<TurnEvent>) -> Vec<TurnEvent> {
    let mut events = Vec::new();
    while let Ok(Some(event)) =
        tokio::time::timeout(std::time::Duration::from_secs(20), rx.recv()).await
    {
        events.push(event);
    }
    events
}

fn write_file(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().expect("file parent")).expect("create parent");
    std::fs::write(path, content).expect("write file");
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

#[tokio::test]
async fn product_eval_read_only_analysis_does_not_touch_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let target = temp.path().join("src/lib.rs");
    write_file(&target, "pub fn value() -> i32 { 1 }\n");
    let engine = engine_with_scripts(temp.path(), vec![final_text("repo has one Rust file")]);

    let (mut rx, _) = engine.submit("summarize this repo read-only");
    let events = drain_events(&mut rx).await;

    assert_eq!(
        std::fs::read_to_string(&target).expect("read target"),
        "pub fn value() -> i32 { 1 }\n"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, TurnEvent::TurnComplete { .. }))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, TurnEvent::WorktreeChanged { .. }))
    );
}

#[tokio::test]
async fn product_eval_single_file_edit_changes_expected_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let target = temp.path().join("src/lib.rs");
    write_file(&target, "pub fn value() -> i32 { 1 }\n");
    let engine = engine_with_scripts(
        temp.path(),
        vec![
            tool_turn(
                "read_1",
                "Read",
                serde_json::json!({ "file_path": path_text(&target) }),
            ),
            tool_turn(
                "edit_1",
                "Edit",
                serde_json::json!({
                    "file_path": path_text(&target),
                    "old_string": "1",
                    "new_string": "2"
                }),
            ),
            final_text("updated value"),
        ],
    );
    set_permission_mode(&engine, PermissionMode::AcceptEdits).await;

    let (mut rx, _) = engine.submit("change value from 1 to 2");
    let events = drain_events(&mut rx).await;

    assert_eq!(
        std::fs::read_to_string(&target).expect("read target"),
        "pub fn value() -> i32 { 2 }\n"
    );
    assert_tool_result(&events, "Edit", false);
}

#[tokio::test]
async fn product_eval_multi_file_edit_changes_both_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("src/first.rs");
    let second = temp.path().join("src/second.rs");
    write_file(&first, "pub const NAME: &str = \"old\";\n");
    write_file(&second, "pub const LABEL: &str = \"old\";\n");
    let engine = engine_with_scripts(temp.path(), multi_file_edit_script(&first, &second));
    set_permission_mode(&engine, PermissionMode::AcceptEdits).await;

    let (mut rx, _) = engine.submit("update both labels");
    let events = drain_events(&mut rx).await;

    assert_eq!(
        std::fs::read_to_string(&first).expect("read first"),
        "pub const NAME: &str = \"new\";\n"
    );
    assert_eq!(
        std::fs::read_to_string(&second).expect("read second"),
        "pub const LABEL: &str = \"new\";\n"
    );
    assert_eq!(tool_result_count(&events, "Edit", false), 2);
}

fn multi_file_edit_script(first: &Path, second: &Path) -> Vec<Vec<StreamEvent>> {
    vec![
        tool_turn(
            "read_a",
            "Read",
            serde_json::json!({ "file_path": path_text(first) }),
        ),
        tool_turn(
            "read_b",
            "Read",
            serde_json::json!({ "file_path": path_text(second) }),
        ),
        replace_old_with_new("edit_a", first),
        replace_old_with_new("edit_b", second),
        final_text("updated both files"),
    ]
}

fn replace_old_with_new(id: &str, path: &Path) -> Vec<StreamEvent> {
    tool_turn(
        id,
        "Edit",
        serde_json::json!({
            "file_path": path_text(path),
            "old_string": "\"old\"",
            "new_string": "\"new\""
        }),
    )
}

#[tokio::test]
async fn product_eval_permission_denial_prevents_file_creation() {
    let temp = tempfile::tempdir().expect("tempdir");
    let target = temp.path().join("src/created.txt");
    let engine = engine_with_scripts(
        temp.path(),
        vec![
            tool_turn(
                "write_1",
                "Write",
                serde_json::json!({
                    "file_path": path_text(&target),
                    "content": "should not exist\n"
                }),
            ),
            final_text("permission denied"),
        ],
    );

    let (mut rx, mut permission_rx) = engine.submit("create a file");
    let prompt = tokio::time::timeout(std::time::Duration::from_secs(5), permission_rx.recv())
        .await
        .expect("permission prompt timeout")
        .expect("permission prompt");
    assert_eq!(prompt.tool_name, "Write");
    prompt
        .response_tx
        .send(PermissionAnswer::Deny)
        .expect("send denial");
    let events = drain_events(&mut rx).await;

    assert!(!target.exists());
    assert_tool_result(&events, "Write", true);
}

#[tokio::test]
async fn product_eval_verify_feedback_recovers_broken_edit() {
    let temp = tempfile::tempdir().expect("tempdir");
    let target = temp.path().join("src/lib.rs");
    write_verify_project_config(temp.path());
    write_file(&target, "pub fn answer() -> i32 { 41 }\n");
    let engine = engine_with_scripts(temp.path(), verify_recovery_script(&target));
    set_permission_mode(&engine, PermissionMode::AcceptEdits).await;

    let (mut rx, _) = engine.submit("change answer to 42 and verify");
    let events = drain_events(&mut rx).await;

    assert_eq!(
        std::fs::read_to_string(&target).expect("read target"),
        "pub fn answer() -> i32 { 42 }\n"
    );
    assert_verify_sequence(&events);
}

fn verify_recovery_script(target: &Path) -> Vec<Vec<StreamEvent>> {
    vec![
        tool_turn(
            "read_1",
            "Read",
            serde_json::json!({ "file_path": path_text(target) }),
        ),
        tool_turn(
            "edit_bad",
            "Edit",
            serde_json::json!({
                "file_path": path_text(target),
                "old_string": "41",
                "new_string": "\"broken\""
            }),
        ),
        final_text("first edit done"),
        tool_turn(
            "read_2",
            "Read",
            serde_json::json!({ "file_path": path_text(target) }),
        ),
        tool_turn(
            "edit_fix",
            "Edit",
            serde_json::json!({
                "file_path": path_text(target),
                "old_string": "\"broken\"",
                "new_string": "42"
            }),
        ),
        final_text("fixed after verify feedback"),
    ]
}

fn write_verify_project_config(root: &Path) {
    write_file(
        &root.join("Cargo.toml"),
        "[package]\nname = \"product-eval\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    let command = write_verify_script(root);
    write_file(
        &root.join(".code-cli/project.toml"),
        &format!(
            "[verify]\ncommand = {command:?}\n\
             on_failure = \"feedback\"\nauto = true\nmax_iterations = 2\n"
        ),
    );
}

fn write_verify_script(root: &Path) -> String {
    if cfg!(windows) {
        let script = root.join("verify.cmd");
        write_file(
            &script,
            "@echo off\r\nfindstr /C:\"42\" \"%~dp0src\\lib.rs\" >nul\r\n",
        );
        script.display().to_string()
    } else {
        let script = root.join("verify.sh");
        write_file(
            &script,
            "#!/bin/sh\ngrep -q \"42\" \"$(dirname \"$0\")/src/lib.rs\"\n",
        );
        format!("sh \"{}\"", script.display())
    }
}

fn assert_tool_result(events: &[TurnEvent], tool_name: &str, is_error: bool) {
    assert!(
        events.iter().any(|event| {
            matches!(
                event,
                TurnEvent::ToolResult { name, is_error: actual, .. }
                    if name == tool_name && *actual == is_error
            )
        }),
        "missing expected {tool_name} tool result"
    );
}

fn tool_result_count(events: &[TurnEvent], tool_name: &str, is_error: bool) -> usize {
    events
        .iter()
        .filter(|event| {
            matches!(
                event,
                TurnEvent::ToolResult { name, is_error: actual, .. }
                    if name == tool_name && *actual == is_error
            )
        })
        .count()
}

fn assert_verify_sequence(events: &[TurnEvent]) {
    let outcomes = events
        .iter()
        .filter_map(|event| match event {
            TurnEvent::VerifyOutcome {
                iteration, outcome, ..
            } => Some((*iteration, outcome.success)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let details = events
        .iter()
        .filter_map(|event| match event {
            TurnEvent::VerifyOutcome {
                command,
                iteration,
                outcome,
                ..
            } => Some(format!(
                "#{iteration} command={command:?} success={} output={:?}",
                outcome.success, outcome.output
            )),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(outcomes, vec![(1, false), (2, true)], "{details}");
}
