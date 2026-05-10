//! pen-pwa editor-server, ported from TypeScript to Rust.
//!
//! The pen-server is the browser-side counterpart of the `Pen` tool: it
//! serves the bundled PWA, accepts a single browser tab over WebSocket, and
//! forwards model-issued RPC commands to that tab. See
//! `docs/PEN_INTEGRATION_PLAN.md` for the full design.
//!
//! ### Phase 1.5 surface (current)
//! - [`serve`] binds an axum server on the configured address.
//! - `GET /health`, `GET /ws`, `POST /rpc`, `POST /ai/open-jsx`,
//!   `POST /ai/save-jsx`, `GET /events` — see the per-route modules.
//! - [`PenServerHandle`] now exposes a typed in-process API
//!   ([`PenServerHandle::rpc`], [`PenServerHandle::open_jsx`],
//!   [`PenServerHandle::save_jsx`], [`PenServerHandle::subscribe_events`])
//!   so the `Pen` tool can drive the server without HTTP roundtrips.
//!   The HTTP handlers are thin adapters on top of [`crate::api`].
//! - [`PenServerHandle`] gracefully shuts down when dropped or via
//!   [`PenServerHandle::shutdown`].
//!
//! ### Coming next (Phase 2+)
//! - Static asset serving for the bundled PWA (`rust-embed`).
//! - `Pen` tool wired into `code-cli-tools` and the TUI slash commands.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

mod acp;
pub mod acp_handler;
mod ai_jsx;
pub mod api;
pub mod error;
mod http;
mod render_guard;
mod sse;
pub mod state;
mod static_assets;
mod ws;

pub use acp_handler::{AcpInProcessHandler, AcpInProcessSession, install_acp_handler};

pub use error::{OpenJsxOutcome, PenError, SaveJsxOutcome, SavePngOutcome};

pub use state::{HealthStatus, SharedState};

/// Default TCP port. Mirrors pen-pwa editor-server so the bundled web
/// PWA (which references `9515` in places) keeps working without rebuild.
pub const DEFAULT_PORT: u16 = 9515;

/// Configuration for [`serve`].
#[derive(Debug, Clone)]
pub struct PenServerConfig {
    /// Bind host. Use `127.0.0.1` for localhost-only (default).
    pub host: String,
    /// TCP port. `0` requests an OS-assigned port (useful in tests).
    pub port: u16,
    /// Per-request deadline for `/rpc`. The default mirrors upstream
    /// pen-pwa's `RPC_TIMEOUT = 30_000`.
    pub rpc_timeout: Duration,
    /// Short ack window for `/ai/open-jsx`'s `load-jsx` round-trip. The
    /// default mirrors upstream's `setTimeout(..., 3000)` — past this we
    /// return `rootId = null` rather than failing the call.
    pub open_jsx_ack_timeout: Duration,
}

impl Default for PenServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: DEFAULT_PORT,
            rpc_timeout: Duration::from_secs(30),
            open_jsx_ack_timeout: Duration::from_secs(3),
        }
    }
}

/// Handle to a running pen-server.
///
/// Drop the handle (or call [`PenServerHandle::shutdown`]) to stop the
/// server. The background task exits gracefully — in-flight requests get to
/// finish.
pub struct PenServerHandle {
    /// Resolved bind address. When `config.port == 0`, this carries the
    /// OS-assigned port — read this rather than the requested port.
    pub addr: SocketAddr,
    state: Arc<SharedState>,
    shutdown: Option<oneshot::Sender<()>>,
    join: JoinHandle<()>,
}

impl PenServerHandle {
    /// URL clients should hit (e.g. `http://127.0.0.1:9515`).
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Shared state, exposed for in-process callers that need raw access.
    /// Most consumers should use the typed methods on this handle
    /// ([`Self::rpc`], [`Self::open_jsx`], [`Self::save_jsx`],
    /// [`Self::subscribe_events`]) instead.
    pub fn state(&self) -> Arc<SharedState> {
        self.state.clone()
    }

    /// Snapshot the `/health` payload without going through HTTP.
    pub async fn health(&self) -> state::HealthStatus {
        self.state.health().await
    }

    /// Block until a browser tab finishes the `register` handshake (i.e.
    /// `/health` would return `status:"ok"` with a token), or `timeout`
    /// elapses. Returns `Some(token)` on success, `None` on timeout.
    ///
    /// In-process push-based equivalent of polling `/health` — wakes up the
    /// instant the dashboard becomes usable, so the `/pen-edit` prep
    /// pipeline does not have to choose between a tight polling loop and
    /// an extra second of latency.
    pub async fn wait_for_client_registered(&self, timeout: std::time::Duration) -> Option<String> {
        self.state.wait_for_client_registered(timeout).await
    }

    /// In-process equivalent of `POST /rpc`. The `body` must be a JSON
    /// object; `type` and `id` are injected before the frame leaves the
    /// wire. No Bearer check — the caller is in the same process and is
    /// trusted by construction.
    pub async fn rpc(&self, body: serde_json::Value) -> Result<serde_json::Value, PenError> {
        api::rpc(&self.state, body).await
    }

    /// In-process equivalent of `POST /ai/open-jsx`.
    ///
    /// `workspace_root`, when provided, prevents the resolved path from
    /// escaping the caller's project. Trusted in-process callers (HTTP
    /// handlers, tests) may pass `None`; the model-facing `Pen` tool
    /// passes `ToolContext.cwd`.
    ///
    /// `initial_content` enables deferred-save mode (the `/pen-edit` prep
    /// pipeline uses it): when the file does not exist on disk, the seed
    /// becomes the document content sent to the dashboard, and the disk
    /// write is deferred to the first `save_jsx`. Pass `None` for legacy
    /// "must already exist" semantics.
    pub async fn open_jsx(
        &self,
        path: &str,
        project_root: Option<&str>,
        workspace_root: Option<&std::path::Path>,
        initial_content: Option<&str>,
    ) -> Result<OpenJsxOutcome, PenError> {
        api::open_jsx(
            &self.state,
            path,
            project_root,
            workspace_root,
            initial_content,
        )
        .await
    }

    /// In-process equivalent of `POST /ai/save-jsx`. When `path` is
    /// `None`, the most recently bound path (set by the last
    /// `open_jsx`) is used.
    ///
    /// See [`Self::open_jsx`] for `workspace_root` semantics.
    pub async fn save_jsx(
        &self,
        content: &str,
        path: Option<&str>,
        workspace_root: Option<&std::path::Path>,
    ) -> Result<SaveJsxOutcome, PenError> {
        api::save_jsx(&self.state, content, path, workspace_root).await
    }

    /// In-process equivalent of `POST /ai/save-png`. Decodes the
    /// base64 payload server-side and writes a `.png` file to disk.
    /// Used by the `/pen-edit` completion phase to persist
    /// `export_image` screenshots without forcing the model to shell
    /// out to a platform-specific base64 decoder.
    ///
    /// See [`Self::open_jsx`] for `workspace_root` semantics.
    pub async fn save_png(
        &self,
        content_base64: &str,
        path: &str,
        workspace_root: Option<&std::path::Path>,
    ) -> Result<SavePngOutcome, PenError> {
        api::save_png(&self.state, content_base64, path, workspace_root).await
    }

    /// Subscribe to the `/events` SSE stream as an in-process consumer.
    /// Returns a fresh `broadcast::Receiver`; messages sent before this
    /// call are not delivered (standard `tokio::sync::broadcast`
    /// semantics).
    pub fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.state.events.subscribe()
    }

    /// Subscribe to bearer-token rotations. The receiver yields a fresh
    /// token string every time the browser slot completes a `register`
    /// handshake — i.e. on first connect *and* on every reconnect. The
    /// initial token is also delivered separately via
    /// [`Self::wait_for_client_registered`]; long-lived consumers should
    /// combine the two so they never miss either edge.
    ///
    /// Standard `tokio::sync::broadcast` semantics: tokens emitted before
    /// `subscribe()` are not replayed.
    pub fn subscribe_token_changes(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.state.subscribe_token_changes()
    }

    /// Stop the server and wait for the background task to exit.
    pub async fn shutdown(mut self) -> Result<()> {
        if let Some(tx) = self.shutdown.take() {
            // Receiver may already be dropped if the task exited on its own
            // (e.g. listener error) — that's fine, treat it as already shut.
            let _ = tx.send(());
        }
        self.join
            .await
            .context("pen-server background task panicked")?;
        Ok(())
    }
}

/// Bind and start the pen-server on the configured address.
///
/// Returns once the listener is bound and serving. The server runs in a
/// background tokio task until the returned handle is dropped or
/// [`PenServerHandle::shutdown`] is called.
pub async fn serve(config: PenServerConfig) -> Result<PenServerHandle> {
    let state = Arc::new(SharedState::new(
        config.rpc_timeout,
        config.open_jsx_ack_timeout,
    ));
    let app = http::routes(state.clone());

    let bind_target = format!("{}:{}", config.host, config.port);
    let addr: SocketAddr = bind_target
        .parse()
        .with_context(|| format!("invalid bind address: {bind_target}"))?;
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("bind {addr}"))?;
    let actual = listener
        .local_addr()
        .context("read local_addr after bind")?;

    let (tx, rx) = oneshot::channel::<()>();
    let join = tokio::spawn(async move {
        let serve_result = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await;
        if let Err(err) = serve_result {
            tracing::error!(?err, "pen-server axum::serve exited with error");
        }
    });

    Ok(PenServerHandle {
        addr: actual,
        state,
        shutdown: Some(tx),
        join,
    })
}
