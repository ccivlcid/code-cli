//! HTTP route registration for the pen-server.
//!
//! Phase 1.5 layout:
//! - `/health`, `/ws`, `/events`, `/ai/open-jsx`, `/ai/save-jsx` — see
//!   the matching modules.
//! - `POST /rpc` — Bearer-authed; delegates to [`crate::api::rpc`].

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header::AUTHORIZATION};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;

use crate::acp;
use crate::ai_jsx;
use crate::api;
use crate::error::PenError;
use crate::sse;
use crate::state::{HealthStatus, SharedState};
use crate::static_assets;
use crate::ws;

/// Build the axum router for the pen-server, wired to the shared state.
///
/// Route ordering note: the API endpoints are registered before the static
/// PWA fallback so axum's matcher resolves `/health`, `/ws`, etc. to their
/// dedicated handlers rather than the SPA fallback.
pub(crate) fn routes(state: Arc<SharedState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws::upgrade))
        .route("/rpc", post(rpc))
        .route("/ai/acp/check", get(acp::check))
        .route("/ai/acp", get(acp::upgrade))
        .route("/ai/open-jsx", post(ai_jsx::open_jsx))
        .route("/ai/save-jsx", post(ai_jsx::save_jsx))
        .route("/ai/save-png", post(ai_jsx::save_png))
        .route("/events", get(sse::events))
        .route("/", get(static_assets::serve_root))
        .route("/{*path}", get(static_assets::serve_path_handler))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn health(State(state): State<Arc<SharedState>>) -> Json<HealthStatus> {
    Json(state.health().await)
}

async fn rpc(
    State(state): State<Arc<SharedState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(resp) = check_bearer(&headers, &state).await {
        return *resp;
    }
    match api::rpc(&state, body).await {
        Ok(payload) => Json(payload).into_response(),
        Err(err) => rpc_error_to_response(err),
    }
}

/// Verify the caller's Bearer token matches the registered browser
/// token. Pulled out of [`api::rpc`] because this is HTTP-only — the
/// in-process `Pen` tool runs as trusted Rust code in the same process
/// and skips the Bearer step.
async fn check_bearer(headers: &HeaderMap, state: &SharedState) -> Result<(), Box<Response>> {
    let expected = {
        let guard = state.browser.read().await;
        guard.as_ref().and_then(|b| b.token.clone())
    };
    let Some(expected) = expected else {
        return Err(Box::new(rpc_error_to_response(PenError::NotConnected)));
    };
    let provided = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    if provided == Some(expected.as_str()) {
        Ok(())
    } else {
        Err(Box::new(error_body(
            StatusCode::UNAUTHORIZED,
            "Unauthorized",
        )))
    }
}

fn rpc_error_to_response(err: PenError) -> Response {
    match err {
        PenError::NotConnected => error_body(StatusCode::SERVICE_UNAVAILABLE, &err.to_string()),
        PenError::Disconnected => error_body(StatusCode::BAD_GATEWAY, &err.to_string()),
        PenError::BrowserError(_) => error_body(StatusCode::BAD_GATEWAY, &err.to_string()),
        PenError::Timeout { .. } => error_body(StatusCode::GATEWAY_TIMEOUT, &err.to_string()),
        PenError::InvalidBody(_) | PenError::InvalidPath(_) => {
            error_body(StatusCode::BAD_REQUEST, &err.to_string())
        }
        // Read/Write don't apply to /rpc, but the exhaustive match keeps
        // future variants honest.
        PenError::Read(_) | PenError::Write(_) => {
            error_body(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string())
        }
    }
}

fn error_body(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}
