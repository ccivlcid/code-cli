//! Local API server: REST + SSE + WebSocket on top of the shared engine.
//!
//! Module map:
//! - [`state`] holds `ServerState` + the idle-engine prune task.
//! - [`auth`] is the bearer-token middleware + CORS localhost predicate.
//! - [`a2a`], [`sse`], [`ws`] are protocol-specific handlers.
//!
//! `run` validates the bind address, builds the state, spawns the prune
//! task, wires the router, and serves. Plain handlers live here because
//! they're thin glue around the shared engine.

use anyhow::{Result, anyhow};
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{
        Method, StatusCode,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use tower_http::cors::{AllowOrigin, CorsLayer};

use code_cli_core::query::TurnEvent;
use code_cli_core::session::Session;
use code_cli_core::{AppConfig, Engine};
use code_cli_provider::LlmProvider;
use code_cli_tools::ToolRegistry;

mod a2a;
mod auth;
mod sse;
mod state;
mod ws;

pub(crate) use auth::{is_localhost_origin, require_bearer_token};
pub(crate) use state::{ServerState, engine_idle_timeout_from_env, spawn_prune_task};

/// Run the local API server.
///
/// Security model: this server binds to `127.0.0.1` by default. When `host` is
/// not a loopback address, `auth_token` MUST be `Some` — startup fails
/// otherwise. When `auth_token` is set, every request must include a matching
/// `Authorization: Bearer <token>` header.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    host: String,
    port: u16,
    provider: Arc<dyn LlmProvider>,
    provider_name: String,
    registry: Arc<ToolRegistry>,
    config: AppConfig,
    agent_runtime: code_cli_core::agent_tool::AgentRuntime,
    auth_token: Option<String>,
) -> Result<()> {
    let is_loopback = matches!(host.as_str(), "127.0.0.1" | "::1" | "localhost");
    if !is_loopback && auth_token.is_none() {
        return Err(anyhow!(
            "Refusing to bind to non-loopback host '{}' without an auth token. \
             Pass --auth-token <TOKEN> or set CODE_CLI_AUTH_TOKEN.",
            host
        ));
    }
    if !is_loopback {
        tracing::warn!(
            "Server bound to non-loopback address '{}'. Bearer-token auth is enabled; \
             keep the token secret and prefer a trusted network boundary.",
            host
        );
    }

    let cwd = std::env::current_dir()?.to_string_lossy().into_owned();
    let state = Arc::new(ServerState {
        provider,
        registry,
        config,
        agent_runtime,
        provider_name,
        cwd,
        auth_token,
        engines: RwLock::new(HashMap::new()),
        engine_idle_timeout: engine_idle_timeout_from_env(),
    });

    spawn_prune_task(state.clone());

    let app = build_router(state);

    let addr = format!("{}:{}", host, port);
    tracing::info!("code-cli API server listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn build_router(state: Arc<ServerState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(is_localhost_origin))
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([CONTENT_TYPE, AUTHORIZATION]);

    Router::new()
        .route("/api/health", get(health))
        .route("/.well-known/agent-card.json", get(a2a::agent_card))
        .route("/a2a", post(a2a::a2a_handler))
        .route("/api/chat", post(chat))
        .route("/api/ws", get(ws::ws_handler))
        .route("/api/tools", get(list_tools))
        .route("/api/sessions", get(list_sessions).post(create_session))
        .route("/api/sessions/save", post(save_session))
        .route(
            "/api/sessions/{id}",
            get(get_session).delete(delete_session),
        )
        .route(
            "/api/sessions/{id}/messages",
            post(sse::stream_session_message),
        )
        .route("/api/sessions/{id}/ws", get(ws::session_ws_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_bearer_token,
        ))
        .layer(cors)
        .layer(DefaultBodyLimit::max(1_048_576)) // 1 MB max request body
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn list_sessions(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    match list_all_sessions(&state).await {
        Ok(sessions) => Json(serde_json::json!({ "sessions": sessions })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn list_all_sessions(state: &Arc<ServerState>) -> Result<Vec<serde_json::Value>> {
    let disk_sessions = Session::list()?;
    let mut seen = HashSet::new();
    let mut sessions = Vec::new();
    for session in disk_sessions {
        seen.insert(session.id.clone());
        sessions.push(serde_json::to_value(session)?);
    }

    for (id, engine) in state.memory_session_ids().await {
        if seen.insert(id.clone()) {
            sessions.push(state.engine_snapshot(&id, &engine).await);
        }
    }

    Ok(sessions)
}

async fn create_session(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    let session_id = uuid::Uuid::new_v4().to_string();
    let _ = state.get_engine(&session_id).await;
    Json(serde_json::json!({ "id": session_id, "session_id": session_id }))
}

async fn get_session(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if !Session::is_valid_id(&id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid session ID" })),
        )
            .into_response();
    }

    if let Some(engine) = state
        .engines
        .read()
        .await
        .get(&id)
        .map(|entry| entry.engine.clone())
    {
        return Json(state.engine_snapshot(&id, &engine).await).into_response();
    }

    match Session::load(&id) {
        Ok(session) => Json(serde_json::json!({
            "id": session.id,
            "provider": session.provider,
            "model": session.model,
            "cwd": session.cwd,
            "message_count": session.messages.len(),
            "created_at": session.created_at,
            "updated_at": session.updated_at,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn delete_session(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    // Validate session ID to prevent path traversal attacks
    if !Session::is_valid_id(&id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid session ID" })),
        )
            .into_response();
    }
    state.engines.write().await.remove(&id);
    let path = dirs::home_dir()
        .unwrap_or_default()
        .join(".code-cli")
        .join("sessions")
        .join(format!("{}.json", id));
    if path.exists()
        && let Err(e) = std::fs::remove_file(&path)
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response();
    }
    Json(serde_json::json!({ "deleted": true })).into_response()
}

async fn save_session(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    let engines = state.engines.read().await;
    let mut saved = 0usize;
    let mut last_error: Option<String> = None;
    for (sid, entry) in engines.iter() {
        let engine = &entry.engine;
        let model = engine.current_model().to_string();
        match engine
            .save_session(&state.provider_name, &model, &state.cwd, &[], 0)
            .await
        {
            Ok(()) => saved += 1,
            Err(e) => {
                tracing::warn!("Failed to save session {}: {}", sid, e);
                last_error = Some(e.to_string());
            }
        }
    }
    if saved == 0 && last_error.is_some() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": last_error.unwrap_or_default() })),
        )
            .into_response();
    }
    Json(serde_json::json!({ "saved": saved })).into_response()
}

#[derive(Deserialize)]
struct ChatRequest {
    message: String,
    #[serde(default)]
    session_id: Option<String>,
    // Will be used for per-request model switching in Phase 2.
    #[allow(dead_code)]
    model: Option<String>,
}

#[derive(Serialize)]
struct ChatResponse {
    session_id: String,
    response: String,
    tool_calls: Vec<ToolCallInfo>,
}

#[derive(Serialize)]
struct ToolCallInfo {
    name: String,
    summary: String,
}

/// REST chat endpoint that collects a full assistant response.
async fn chat(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<ChatRequest>,
) -> impl IntoResponse {
    let session_id = req
        .session_id
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if !Session::is_valid_id(&session_id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid session ID" })),
        )
            .into_response();
    }

    let engine = state.get_engine(&session_id).await;
    let mut rx = {
        let (rx, perm_rx) = engine.submit(&req.message);
        sse::deny_permission_prompts(perm_rx);
        rx
    };

    let (response_text, tool_calls) = match collect_chat_response(&engine, &mut rx).await {
        Ok(result) => result,
        Err(msg) => return Json(serde_json::json!({ "error": msg })).into_response(),
    };

    Json(ChatResponse {
        session_id,
        response: response_text,
        tool_calls,
    })
    .into_response()
}

async fn collect_chat_response(
    engine: &Arc<Engine>,
    rx: &mut mpsc::UnboundedReceiver<TurnEvent>,
) -> Result<(String, Vec<ToolCallInfo>), String> {
    let mut response_text = String::new();
    let mut tool_calls = Vec::new();
    while let Some(event) = rx.recv().await {
        match event {
            TurnEvent::TextDelta(text) => response_text.push_str(&text),
            TurnEvent::ToolResult { name, summary, .. } => {
                tool_calls.push(ToolCallInfo { name, summary });
            }
            TurnEvent::ToolContextUpdated(tool_ctx) => {
                *engine.tool_ctx.write().await = tool_ctx;
            }
            TurnEvent::TurnComplete { .. } => break,
            TurnEvent::Error(msg) => return Err(msg),
            _ => {}
        }
    }
    Ok((response_text, tool_calls))
}

/// List registered tools.
async fn list_tools(State(state): State<Arc<ServerState>>) -> impl IntoResponse {
    let defs = state.registry.tool_definitions();
    Json(defs)
}

#[cfg(test)]
mod tests;
