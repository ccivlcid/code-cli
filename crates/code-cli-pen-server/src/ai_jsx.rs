//! HTTP wrappers for `/ai/open-jsx` and `/ai/save-jsx`. The real work
//! lives in [`crate::api`]; this module is just the JSON ↔ outcome ↔
//! [`PenError`] adapter that maps to HTTP status codes.
//!
//! These routes are localhost-only (the server binds 127.0.0.1) and
//! carry no auth — they have to be reachable from any AI invoker without
//! coordinating on the WebSocket Bearer token. Defense-in-depth is in
//! [`crate::api::validate_jsx_path`].

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use crate::api;
use crate::error::PenError;
use crate::state::SharedState;

#[derive(Debug, Deserialize)]
pub(crate) struct OpenJsxBody {
    pub path: Option<String>,
    #[serde(rename = "projectRoot")]
    pub project_root: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SaveJsxBody {
    pub content: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SavePngBody {
    /// Base64-encoded PNG payload, typically straight from the
    /// `export_image` RPC response.
    #[serde(rename = "contentBase64")]
    pub content_base64: Option<String>,
    pub path: Option<String>,
}

pub(crate) async fn open_jsx(
    State(state): State<Arc<SharedState>>,
    Json(body): Json<OpenJsxBody>,
) -> Response {
    let raw_path = body.path.unwrap_or_default();
    // HTTP callers are trusted (localhost only) and don't carry a
    // workspace boundary — the model-facing PenTool enforces that.
    // `initial_content` is the deferred-save seed used by the in-process
    // /pen-edit prep pipeline. HTTP `/ai/open-jsx` keeps strict
    // "must already exist" semantics by passing `None`.
    match api::open_jsx(&state, &raw_path, body.project_root.as_deref(), None, None).await {
        Ok(outcome) => Json(json!({
            "ok": true,
            "path": outcome.path.display().to_string(),
            "bytes": outcome.bytes,
            "rootId": outcome.root_id,
        }))
        .into_response(),
        Err(err) => to_response(err),
    }
}

pub(crate) async fn save_jsx(
    State(state): State<Arc<SharedState>>,
    Json(body): Json<SaveJsxBody>,
) -> Response {
    let Some(content) = body.content else {
        return error_body(StatusCode::BAD_REQUEST, "body.content is required");
    };
    // Server-side React-shape validation was removed in Round 13: it
    // wrongly rejected the Tauri canvas Ctrl+S path (which legitimately
    // saves `<Frame ...>` canvas state). Defense against canvas-dump
    // saves now lives in the prompt — see `pen_edit_*.md` HARD RULES
    // forbidding `export_jsx`/`get_jsx`/`export`. Risk: a future model
    // that ignores those rules can land a non-React file here, but the
    // user always re-runs /pen-edit to regenerate.
    match api::save_jsx(&state, &content, body.path.as_deref(), None).await {
        Ok(outcome) => Json(json!({
            "ok": true,
            "path": outcome.path.display().to_string(),
            "bytes": outcome.bytes,
        }))
        .into_response(),
        Err(err) => to_response(err),
    }
}

pub(crate) async fn save_png(
    State(state): State<Arc<SharedState>>,
    Json(body): Json<SavePngBody>,
) -> Response {
    let Some(content_base64) = body.content_base64 else {
        return error_body(StatusCode::BAD_REQUEST, "body.contentBase64 is required");
    };
    let Some(path) = body.path else {
        return error_body(StatusCode::BAD_REQUEST, "body.path is required");
    };
    match api::save_png(&state, &content_base64, &path, None).await {
        Ok(outcome) => Json(json!({
            "ok": true,
            "path": outcome.path.display().to_string(),
            "bytes": outcome.bytes,
        }))
        .into_response(),
        Err(err) => to_response(err),
    }
}

/// Map a [`PenError`] to the HTTP-facing `(status, body)` shape that
/// upstream pen-pwa uses.
fn to_response(err: PenError) -> Response {
    match err {
        PenError::NotConnected => error_body(StatusCode::SERVICE_UNAVAILABLE, &err.to_string()),
        PenError::Disconnected => error_body(StatusCode::SERVICE_UNAVAILABLE, &err.to_string()),
        PenError::InvalidPath(_) | PenError::InvalidBody(_) => {
            error_body(StatusCode::BAD_REQUEST, &err.to_string())
        }
        PenError::Read(_) => error_body(StatusCode::BAD_REQUEST, &err.to_string()),
        PenError::Write(_) => error_body(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
        PenError::Timeout { .. } => error_body(StatusCode::GATEWAY_TIMEOUT, &err.to_string()),
        PenError::BrowserError(_) => error_body(StatusCode::BAD_GATEWAY, &err.to_string()),
    }
}

fn error_body(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "ok": false, "error": message }))).into_response()
}
