use super::*;
use crate::auth::constant_time_eq;
use axum::http::HeaderValue;
use axum::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, ORIGIN};
use code_cli_provider::{
    CompletionRequest, ProviderError, StopReason, StreamEvent, StreamResult, TokenUsage,
};
use tokio::net::TcpListener;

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

/// Build a `ServerState` rooted at a fresh `tempfile::TempDir`. The caller
/// must hold the returned `TempDir` for the duration of the test — when it
/// drops, the temp directory (and any `.code-cli/index/` shards the
/// background graph-build wrote there) is removed automatically.
///
/// Without this isolation, tests that call `Engine::new_*` against the
/// process cwd (which is typically `crates/code-cli-server/`) would leave
/// stale `.code-cli/index/` artifacts in the workspace.
fn test_state(provider: Arc<dyn LlmProvider>) -> (Arc<ServerState>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let config = AppConfig::default();
    let registry = Arc::new(ToolRegistry::new());
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let state = Arc::new(ServerState {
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

async fn spawn_test_server(
    provider: Arc<dyn LlmProvider>,
) -> (String, tokio::task::JoinHandle<()>, tempfile::TempDir) {
    let (state, tmp) = test_state(provider);
    let app = build_router(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test server");
    let addr = listener.local_addr().expect("local address");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), handle, tmp)
}

#[tokio::test]
async fn documented_session_routes_stream_and_report_in_memory_session() {
    let (base, handle, _tmpdir) = spawn_test_server(Arc::new(OneShotProvider)).await;
    let client = reqwest::Client::new();

    let health: serde_json::Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .expect("health response")
        .json()
        .await
        .expect("health json");
    assert_eq!(health["status"], "ok");

    let created: serde_json::Value = client
        .post(format!("{base}/api/sessions"))
        .send()
        .await
        .expect("create session response")
        .json()
        .await
        .expect("create session json");
    let id = created["id"].as_str().expect("session id");
    assert_eq!(created["session_id"], id);

    let session: serde_json::Value = client
        .get(format!("{base}/api/sessions/{id}"))
        .send()
        .await
        .expect("get session response")
        .json()
        .await
        .expect("get session json");
    assert_eq!(session["id"], id);

    let sse_body = client
        .post(format!("{base}/api/sessions/{id}/messages"))
        .json(&serde_json::json!({ "content": "hello" }))
        .send()
        .await
        .expect("stream response")
        .text()
        .await
        .expect("stream body");
    assert!(sse_body.contains("event: text_delta"));
    assert!(sse_body.contains("\"text\":\"hello\""));
    assert!(sse_body.contains("event: usage"));
    assert!(sse_body.contains("\"output_tokens\":5"));
    assert!(sse_body.contains("event: done"));
    assert!(sse_body.contains("\"metrics\""));
    assert!(sse_body.contains("\"provider\":\"one-shot\""));

    handle.abort();
}

#[tokio::test]
async fn cors_allows_only_localhost_origins() {
    let (base, handle, _tmpdir) = spawn_test_server(Arc::new(OneShotProvider)).await;
    let client = reqwest::Client::new();

    let allowed = client
        .get(format!("{base}/api/health"))
        .header(ORIGIN, "http://localhost:5173")
        .send()
        .await
        .expect("allowed origin response");
    assert_eq!(
        allowed
            .headers()
            .get(ACCESS_CONTROL_ALLOW_ORIGIN)
            .expect("allowed origin header"),
        "http://localhost:5173"
    );

    let blocked = client
        .get(format!("{base}/api/health"))
        .header(ORIGIN, "https://example.com")
        .send()
        .await
        .expect("blocked origin response");
    assert!(blocked.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN).is_none());

    handle.abort();
}

#[test]
fn localhost_origin_predicate_rejects_lookalike_hosts() {
    let parts = http_request_parts();

    assert!(is_localhost_origin(
        &HeaderValue::from_static("http://127.0.0.1:3000"),
        &parts
    ));
    assert!(is_localhost_origin(
        &HeaderValue::from_static("http://[::1]:3000"),
        &parts
    ));
    assert!(!is_localhost_origin(
        &HeaderValue::from_static("http://localhost.evil.example"),
        &parts
    ));
    assert!(!is_localhost_origin(
        &HeaderValue::from_static("null"),
        &parts
    ));
}

fn http_request_parts() -> axum::http::request::Parts {
    axum::http::Request::builder()
        .uri("/api/health")
        .body(())
        .expect("request")
        .into_parts()
        .0
}

/// Variant of `test_state` that pins an `auth_token` so the bearer-token
/// middleware activates.
fn test_state_with_token(
    provider: Arc<dyn LlmProvider>,
    token: &str,
) -> (Arc<ServerState>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let config = AppConfig::default();
    let registry = Arc::new(ToolRegistry::new());
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let state = Arc::new(ServerState {
        provider,
        registry,
        config,
        agent_runtime,
        provider_name: "test".to_string(),
        cwd: tmp.path().to_string_lossy().into_owned(),
        auth_token: Some(token.to_string()),
        engines: RwLock::new(HashMap::new()),
        engine_idle_timeout: std::time::Duration::from_secs(60 * 60 * 24 * 365),
    });
    (state, tmp)
}

async fn spawn_authenticated_server(
    provider: Arc<dyn LlmProvider>,
    token: &str,
) -> (String, tokio::task::JoinHandle<()>, tempfile::TempDir) {
    let (state, tmp) = test_state_with_token(provider, token);
    let app = build_router(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test server");
    let addr = listener.local_addr().expect("local address");
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), handle, tmp)
}

#[tokio::test]
async fn bearer_auth_rejects_missing_and_wrong_tokens_but_allows_correct() {
    let (base, handle, _tmpdir) =
        spawn_authenticated_server(Arc::new(OneShotProvider), "secret-token").await;
    let client = reqwest::Client::new();

    // No token → 401 on protected route.
    let missing = client
        .post(format!("{base}/api/sessions"))
        .send()
        .await
        .expect("missing-token response");
    assert_eq!(missing.status(), reqwest::StatusCode::UNAUTHORIZED);

    // Wrong token → 401.
    let wrong = client
        .post(format!("{base}/api/sessions"))
        .bearer_auth("wrong-token")
        .send()
        .await
        .expect("wrong-token response");
    assert_eq!(wrong.status(), reqwest::StatusCode::UNAUTHORIZED);

    // Length-mismatched token → 401 (guards constant-time path).
    let short = client
        .post(format!("{base}/api/sessions"))
        .bearer_auth("x")
        .send()
        .await
        .expect("short-token response");
    assert_eq!(short.status(), reqwest::StatusCode::UNAUTHORIZED);

    // Correct token → 200.
    let ok = client
        .post(format!("{base}/api/sessions"))
        .bearer_auth("secret-token")
        .send()
        .await
        .expect("correct-token response");
    assert_eq!(ok.status(), reqwest::StatusCode::OK);

    handle.abort();
}

#[tokio::test]
async fn bearer_auth_exempts_health_for_liveness_probes() {
    let (base, handle, _tmpdir) =
        spawn_authenticated_server(Arc::new(OneShotProvider), "secret-token").await;
    let client = reqwest::Client::new();

    let resp = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .expect("health response");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);

    handle.abort();
}

#[test]
fn constant_time_eq_rejects_mismatch_and_length_difference() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"abcd"));
    assert!(constant_time_eq(b"", b""));
}

#[tokio::test]
async fn prune_idle_engines_evicts_after_timeout() {
    let provider: Arc<dyn LlmProvider> = Arc::new(OneShotProvider);
    let tmp = tempfile::tempdir().expect("tempdir");
    let registry = Arc::new(ToolRegistry::new());
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let state = Arc::new(ServerState {
        provider,
        registry,
        config: AppConfig::default(),
        agent_runtime,
        provider_name: "test".to_string(),
        cwd: tmp.path().to_string_lossy().into_owned(),
        auth_token: None,
        engines: RwLock::new(HashMap::new()),
        engine_idle_timeout: std::time::Duration::from_millis(50),
    });

    let session_id = uuid::Uuid::new_v4().to_string();
    let _engine = state.get_engine(&session_id).await;
    assert_eq!(state.engines.read().await.len(), 1);

    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    state.prune_idle_engines().await;
    assert!(
        state.engines.read().await.is_empty(),
        "prune must evict engine idle past timeout"
    );

    // Re-using the same id rehydrates a fresh entry — guarantees the prune
    // doesn't strand the session forever.
    let _engine2 = state.get_engine(&session_id).await;
    assert_eq!(state.engines.read().await.len(), 1);
}

#[tokio::test]
async fn prune_idle_engines_keeps_recently_touched_entries() {
    let provider: Arc<dyn LlmProvider> = Arc::new(OneShotProvider);
    let tmp = tempfile::tempdir().expect("tempdir");
    let registry = Arc::new(ToolRegistry::new());
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let state = Arc::new(ServerState {
        provider,
        registry,
        config: AppConfig::default(),
        agent_runtime,
        provider_name: "test".to_string(),
        cwd: tmp.path().to_string_lossy().into_owned(),
        auth_token: None,
        engines: RwLock::new(HashMap::new()),
        engine_idle_timeout: std::time::Duration::from_millis(200),
    });

    let session_id = uuid::Uuid::new_v4().to_string();
    let _engine = state.get_engine(&session_id).await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // Touch via get_engine just before pruning — last_access updates and the
    // entry survives.
    let _engine = state.get_engine(&session_id).await;
    state.prune_idle_engines().await;
    assert_eq!(state.engines.read().await.len(), 1);
}

#[tokio::test]
async fn run_refuses_non_loopback_without_auth_token() {
    let provider: Arc<dyn LlmProvider> = Arc::new(OneShotProvider);
    let registry = Arc::new(ToolRegistry::new());
    let agent_runtime =
        code_cli_core::agent_tool::AgentRuntime::new(provider.clone(), "test-model".to_string());
    let result = super::run(
        "0.0.0.0".to_string(),
        0,
        provider,
        "test".to_string(),
        registry,
        AppConfig::default(),
        agent_runtime,
        None,
    )
    .await;
    let err = result.expect_err("should refuse non-loopback bind without token");
    let message = err.to_string();
    assert!(
        message.contains("Refusing to bind") && message.contains("auth token"),
        "unexpected error: {message}"
    );
}
