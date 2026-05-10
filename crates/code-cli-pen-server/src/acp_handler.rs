//! Pluggable in-process ACP handler.
//!
//! The default `/ai/acp` route spawns the requested CLI as a child process
//! and proxies its stdio over the WebSocket. That model is correct for
//! third-party CLIs (claude, codex, gemini) but wasteful for code-cli itself
//! because pen-server already lives inside the code-cli binary — booting
//! another code-cli process per dashboard message just to run our own
//! `Engine` adds ~150-500 ms of spawn + init overhead and forfeits any
//! conversation state across messages.
//!
//! When a code-cli runtime registers an [`AcpInProcessHandler`] (typically
//! at startup, via [`install_acp_handler`]), the WS upgrade handler
//! short-circuits the spawn fallback for `command=code-cli` and instead:
//!
//! 1. Calls [`AcpInProcessHandler::open_session`] once per WebSocket
//!    connection, getting a fresh [`AcpInProcessSession`].
//! 2. Forwards each text message from the client to
//!    [`AcpInProcessSession::submit`]; the session pushes back NDJSON
//!    lines (one per `frames.send(...)`), which pen-server wraps into
//!    `Message::Text` frames terminated by `"\n"` so the client parses
//!    them with the same line splitter it uses against the spawn proxy.
//! 3. Drops the session when the WebSocket closes — implementations are
//!    expected to release any per-conversation resources at that point.
//!
//! Implementations must keep `submit` self-contained: it returns once the
//! current turn is fully drained (TurnComplete or Error frame emitted),
//! so the next user message can be received in order.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use tokio::sync::mpsc;

/// Factory: produces a fresh [`AcpInProcessSession`] for each new
/// WebSocket connection.
#[async_trait]
pub trait AcpInProcessHandler: Send + Sync {
    async fn open_session(&self) -> Box<dyn AcpInProcessSession + Send>;

    /// Pre-create a session and cache it so the next `open_session()`
    /// call returns instantly. Called on a background tokio task when
    /// the dashboard pings `/ai/acp/check?command=code-cli` — by the
    /// time the user types and sends a message, the Engine + permission
    /// context are already paid for.
    ///
    /// Default no-op: implementations that can pre-warm should override.
    async fn warmup(&self) {}
}

/// Per-connection session. Multi-turn capable: a single session may
/// receive several `submit` calls for follow-up messages, and the
/// implementation is free to reuse engine / conversation state across
/// them.
#[async_trait]
pub trait AcpInProcessSession: Send {
    /// Drive one turn of the conversation. Implementations send NDJSON
    /// lines (no trailing newline) into `frames`, then return when the
    /// turn finishes. Pen-server wraps each line in a WS text frame
    /// terminated by `\n` for client compatibility.
    async fn submit(&mut self, prompt: String, frames: mpsc::UnboundedSender<String>);
}

static HANDLER: OnceLock<Arc<dyn AcpInProcessHandler>> = OnceLock::new();

/// Register the handler that satisfies in-process code-cli ACP traffic.
/// Idempotent — the first install wins; subsequent calls are silently
/// ignored. Call at startup before any client connects.
pub fn install_acp_handler(handler: Arc<dyn AcpInProcessHandler>) {
    let _ = HANDLER.set(handler);
}

pub(crate) fn get_acp_handler() -> Option<Arc<dyn AcpInProcessHandler>> {
    HANDLER.get().cloned()
}
