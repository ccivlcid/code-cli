//! Bearer-token middleware + localhost-CORS predicates.
//!
//! `require_bearer_token` is a no-op when `state.auth_token` is `None`
//! (loopback bind). When set, every request must carry a matching
//! `Authorization: Bearer <token>` header except `/api/health` and
//! `/.well-known/agent-card.json`, which stay open so liveness probes
//! and well-known discovery don't have to ship the secret. Token equality
//! runs in constant time to avoid timing side channels.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header::AUTHORIZATION};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::state::ServerState;

pub(crate) async fn require_bearer_token(
    State(state): State<Arc<ServerState>>,
    request: Request,
    next: Next,
) -> Response {
    let Some(expected) = state.auth_token.as_deref() else {
        return next.run(request).await;
    };
    if request.uri().path() == "/api/health"
        || request.uri().path() == "/.well-known/agent-card.json"
    {
        return next.run(request).await;
    }
    let provided = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim);
    match provided {
        Some(token) if constant_time_eq(token.as_bytes(), expected.as_bytes()) => {
            next.run(request).await
        }
        _ => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// Constant-time byte comparison to avoid timing side channels on token
/// validation. Returns `false` immediately on length mismatch (length is not
/// secret here).
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn is_localhost_origin(origin: &HeaderValue, _parts: &Parts) -> bool {
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    let Some(authority) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    is_localhost_authority(authority)
}

fn is_localhost_authority(authority: &str) -> bool {
    matches!(authority, "localhost" | "127.0.0.1" | "[::1]")
        || authority.starts_with("localhost:")
        || authority.starts_with("127.0.0.1:")
        || authority.starts_with("[::1]:")
}
