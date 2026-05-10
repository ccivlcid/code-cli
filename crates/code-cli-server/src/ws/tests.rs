use super::*;
use axum::{Router, routing::get};
use code_cli_core::AppConfig;
use code_cli_provider::{
    CompletionRequest, LlmProvider, ProviderError, StopReason, StreamEvent, StreamResult,
    TokenUsage,
};
use code_cli_tools::{Tool, ToolContext, ToolRegistry, ToolResult};
use futures::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::Message as ClientMessage;

struct SlowProvider;

#[async_trait::async_trait]
impl LlmProvider for SlowProvider {
    fn name(&self) -> &str {
        "slow"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let stream = futures::stream::unfold(0usize, |count| async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            Some((
                Ok(StreamEvent::TextDelta {
                    text: format!("tick-{count}"),
                }),
                count + 1,
            ))
        });
        Ok(Box::pin(stream))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct OneShotProvider;

#[async_trait::async_trait]
impl LlmProvider for OneShotProvider {
    fn name(&self) -> &str {
        "one-shot"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let events = vec![
            Ok(StreamEvent::TextDelta {
                text: "hello".to_string(),
            }),
            Ok(StreamEvent::Usage(TokenUsage {
                input_tokens: 12,
                output_tokens: 5,
                cache_read_tokens: None,
                cache_creation_tokens: None,
            })),
            Ok(StreamEvent::MessageStop {
                stop_reason: StopReason::EndTurn,
            }),
        ];
        Ok(Box::pin(futures::stream::iter(events)))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct ToolUseProvider {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl LlmProvider for ToolUseProvider {
    fn name(&self) -> &str {
        "tool-use"
    }

    async fn stream_completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let call_index = self.calls.fetch_add(1, Ordering::SeqCst);
        let events = if call_index == 0 {
            vec![
                Ok(StreamEvent::ToolUseComplete {
                    id: "tool-1".to_string(),
                    name: "NeedsApproval".to_string(),
                    input: serde_json::json!({}),
                }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::ToolUse,
                }),
            ]
        } else {
            vec![
                Ok(StreamEvent::TextDelta {
                    text: "after-tool".to_string(),
                }),
                Ok(StreamEvent::MessageStop {
                    stop_reason: StopReason::EndTurn,
                }),
            ]
        };
        Ok(Box::pin(futures::stream::iter(events)))
    }

    fn context_window(&self, _model: &str) -> u32 {
        100_000
    }

    fn max_output_tokens(&self, _model: &str) -> u32 {
        4096
    }
}

struct NeedsApprovalTool;

#[async_trait::async_trait]
impl Tool for NeedsApprovalTool {
    fn name(&self) -> &str {
        "NeedsApproval"
    }

    fn description(&self) -> &str {
        "Test tool that requires interactive permission."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }

    async fn call(&self, _input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
        ToolResult::text("approved")
    }
}

/// Build a `ServerState` rooted at a fresh `tempfile::TempDir`. Caller must
/// hold the returned `TempDir` until the test finishes — see `server_state`
/// in `crates/code-cli-server/src/tests.rs` for the same pattern and rationale.
fn server_state(provider: Arc<dyn LlmProvider>) -> (Arc<crate::ServerState>, tempfile::TempDir) {
    server_state_with_registry(provider, Arc::new(ToolRegistry::new()))
}

fn server_state_with_registry(
    provider: Arc<dyn LlmProvider>,
    registry: Arc<ToolRegistry>,
) -> (Arc<crate::ServerState>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let config = AppConfig::default();
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let state = Arc::new(crate::ServerState {
        provider,
        registry,
        config,
        agent_runtime,
        provider_name: "test".to_string(),
        cwd: tmp.path().to_string_lossy().into_owned(),
        auth_token: None,
        engines: RwLock::new(HashMap::new()),
        engine_idle_timeout: std::time::Duration::from_secs(60 * 60 * 24 * 365),
    });
    (state, tmp)
}

async fn spawn_ws_server(
    provider: Arc<dyn LlmProvider>,
) -> (String, tokio::task::JoinHandle<()>, tempfile::TempDir) {
    let (state, tmp) = server_state(provider);
    let app = Router::new()
        .route("/api/ws", get(ws_handler))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test server");
    let addr = listener.local_addr().expect("local address");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("ws://{addr}/api/ws"), handle, tmp)
}

async fn spawn_session_ws_server(
    provider: Arc<dyn LlmProvider>,
    registry: Arc<ToolRegistry>,
) -> (String, tokio::task::JoinHandle<()>, tempfile::TempDir) {
    let (state, tmp) = server_state_with_registry(provider, registry);
    let app = Router::new()
        .route("/api/sessions/{id}/ws", get(session_ws_handler))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test server");
    let addr = listener.local_addr().expect("local address");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (
        format!("ws://{addr}/api/sessions/test-session/ws"),
        handle,
        tmp,
    )
}

async fn next_ws_json(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> serde_json::Value {
    let frame = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .expect("websocket frame timeout")
        .expect("websocket closed")
        .expect("websocket frame");
    let text = frame.into_text().expect("text frame");
    serde_json::from_str(&text).expect("json frame")
}

#[tokio::test]
async fn websocket_submit_streams_text_and_done() {
    let (url, handle, _tmpdir) = spawn_ws_server(Arc::new(OneShotProvider)).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("connect websocket");

    ws.send(ClientMessage::Text(
        serde_json::json!({"type": "submit", "content": "hello"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send submit");

    let text = next_ws_json(&mut ws).await;
    let usage = next_ws_json(&mut ws).await;
    let done = next_ws_json(&mut ws).await;

    assert_eq!(text["type"], "text_delta");
    assert_eq!(text["text"], "hello");
    assert_eq!(usage["type"], "usage");
    assert_eq!(usage["usage"]["output_tokens"], 5);
    assert_eq!(done["type"], "done");
    assert_eq!(done["metrics"]["provider"], "one-shot");
    assert!(done["metrics"]["total_ms"].is_number());
    assert!(done["usage"].is_object());

    handle.abort();
}

#[tokio::test]
async fn websocket_cancel_finishes_running_turn() {
    let (url, handle, _tmpdir) = spawn_ws_server(Arc::new(SlowProvider)).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("connect websocket");

    ws.send(ClientMessage::Text(
        serde_json::json!({"type": "submit", "content": "hello"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send submit");
    assert_eq!(next_ws_json(&mut ws).await["type"], "text_delta");

    ws.send(ClientMessage::Text(
        serde_json::json!({"type": "cancel"}).to_string().into(),
    ))
    .await
    .expect("send cancel");

    for _ in 0..8 {
        let event = next_ws_json(&mut ws).await;
        if event["type"] == "done" {
            handle.abort();
            return;
        }
    }

    handle.abort();
    panic!("cancelled websocket turn did not finish");
}

#[tokio::test]
async fn session_websocket_permission_response_allows_tool_to_continue() {
    let mut registry = ToolRegistry::new();
    registry.register(NeedsApprovalTool);
    let provider = Arc::new(ToolUseProvider {
        calls: AtomicUsize::new(0),
    });
    let (url, handle, _tmpdir) = spawn_session_ws_server(provider, Arc::new(registry)).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("connect websocket");

    ws.send(ClientMessage::Text(
        serde_json::json!({"type": "submit", "content": "use the tool"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send submit");

    let mut permission_id = None;
    for _ in 0..4 {
        let event = next_ws_json(&mut ws).await;
        if event["type"] == "permission_required" {
            assert_eq!(event["tool"], "NeedsApproval");
            permission_id = event["tool_use_id"].as_str().map(str::to_string);
            break;
        }
    }
    let permission_id = permission_id.expect("permission request");

    ws.send(ClientMessage::Text(
        serde_json::json!({
            "type": "permission_response",
            "tool_use_id": permission_id,
            "answer": "allow"
        })
        .to_string()
        .into(),
    ))
    .await
    .expect("send permission response");

    let mut saw_tool_result = false;
    let mut saw_text = false;
    for _ in 0..8 {
        let event = next_ws_json(&mut ws).await;
        match event["type"].as_str() {
            Some("tool_result") => {
                saw_tool_result = true;
                assert_eq!(event["tool"], "NeedsApproval");
                assert_eq!(event["is_error"], false);
            }
            Some("text_delta") => {
                saw_text = event["text"] == "after-tool";
            }
            Some("done") => {
                handle.abort();
                assert!(saw_tool_result);
                assert!(saw_text);
                return;
            }
            _ => {}
        }
    }

    handle.abort();
    panic!("permission-approved websocket turn did not finish");
}
