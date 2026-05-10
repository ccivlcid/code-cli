//! Public error and outcome types for the in-process pen-server API.
//!
//! The HTTP layer maps these to status codes; the `Pen` tool consumes
//! them directly without going through HTTP.

use std::path::PathBuf;
use std::time::Duration;

use thiserror::Error;

/// Anything the pen-server in-process API can fail with.
///
/// Variants preserve enough structure that callers can decide between
/// "the user is offline, let them know" and "the request itself was bad".
#[derive(Debug, Error)]
pub enum PenError {
    /// Browser is not connected, or has not registered a token yet.
    #[error("dashboard is not connected. Open http://127.0.0.1:9515 in a browser first.")]
    NotConnected,
    /// Browser dropped between request send and response receive.
    #[error("browser disconnected mid-request")]
    Disconnected,
    /// Browser produced an `{ok: false, error: ...}` response.
    #[error("rpc error from browser: {0}")]
    BrowserError(String),
    /// Per-request deadline elapsed.
    #[error("rpc timed out after {timeout:?}")]
    Timeout { timeout: Duration },
    /// Path supplied to `/ai/*-jsx` failed validation (empty, null byte,
    /// non-`.jsx` extension, etc.).
    #[error("invalid path: {0}")]
    InvalidPath(String),
    /// `tokio::fs::read_to_string` returned an error.
    #[error("read failed: {0}")]
    Read(String),
    /// `tokio::fs::write` returned an error.
    #[error("write failed: {0}")]
    Write(String),
    /// Caller supplied an RPC body that wasn't a JSON object.
    #[error("invalid request body: {0}")]
    InvalidBody(String),
}

/// Successful return from `open_jsx`. Mirrors the JSON the upstream
/// pen-pwa dashboard expects.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OpenJsxOutcome {
    pub path: PathBuf,
    pub bytes: usize,
    /// Browser-issued root id. `None` when the dashboard didn't ack
    /// within `open_jsx_ack_timeout`; the caller can still proceed —
    /// upstream behaviour is identical.
    pub root_id: Option<String>,
}

/// Successful return from `save_jsx`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SaveJsxOutcome {
    pub path: PathBuf,
    pub bytes: usize,
}

/// Successful return from `save_png`. Same shape as `SaveJsxOutcome`
/// but reported separately so the JSON payloads stay
/// distinguishable in logs and prompt outputs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SavePngOutcome {
    pub path: PathBuf,
    pub bytes: usize,
}
