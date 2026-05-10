//! WebSocket upgrade handler — owns the lifecycle of the single browser tab
//! that drives the dashboard.
//!
//! Connection model (mirrors pen-pwa editor-server `server.ts`):
//! - At most one browser tab is active at a time. A second connection
//!   replaces the first; the displaced tab's outbound channel is dropped,
//!   which causes its writer task to exit and the socket to close.
//! - The browser issues `{type: "register", token: ...}` after the socket
//!   opens. Once stored, that token is required as `Authorization:
//!   Bearer <token>` on `/rpc` calls (Phase 1.3).
//! - Outbound frames are queued through an mpsc channel so the writer task
//!   can live independently of the reader and the in-process `Pen` tool can
//!   enqueue without awaiting socket I/O.

use std::sync::Arc;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use futures::{SinkExt, StreamExt};
use tokio::sync::{mpsc, oneshot};

use crate::state::{BrowserConnection, ConnectionId, SharedState, next_connection_id};

/// WS close code sent to a tab that is being displaced by a newer
/// connection. The PWA's `ws.onclose` handler skips its reconnect timer
/// when it sees this code, mirroring upstream pen-pwa's
/// `close(4000, 'Replaced by another browser')`. Without this code the
/// displaced tab would loop on reconnect → instant replace → close.
const WS_CLOSE_REPLACED: u16 = 4000;
const WS_CLOSE_REPLACED_REASON: &str = "Replaced by another browser";

/// Maximum length of a malformed-message preview written to logs. Keeps a
/// runaway client from filling the log file.
const MALFORMED_LOG_PREVIEW_CHARS: usize = 200;

pub(crate) async fn upgrade(
    ws: WebSocketUpgrade,
    State(state): State<Arc<SharedState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

/// Drive the per-connection lifecycle on an already-upgraded `WebSocket`.
///
/// Exposed so `static_assets::serve_root` can dispatch root-path WS
/// upgrades through the same handler, since the vendored pen-pwa bundle
/// opens its WebSocket against `ws://host:port/` rather than `/ws`.
pub(crate) async fn handle_socket(socket: WebSocket, state: Arc<SharedState>) {
    let id = next_connection_id();
    let (mut sink, mut stream) = socket.split();
    let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<String>();
    let (close_replaced_tx, mut close_replaced_rx) = oneshot::channel::<()>();

    let prev = state
        .replace_browser(BrowserConnection {
            id,
            token: None,
            outbound: outbound_tx,
            close_replaced: Some(close_replaced_tx),
        })
        .await;
    if let Some(mut prev) = prev {
        // Tell the previous writer task to send a `Close { code: 4000 }`
        // frame BEFORE we drop its mpsc sender. Without this the displaced
        // tab's `ws.onclose` would see a generic abnormal-close, fall into
        // its 2-second reconnect timer, immediately replace the new tab,
        // and ping-pong forever.
        if let Some(tx) = prev.close_replaced.take() {
            let _ = tx.send(());
        }
        // Dropping the old sender then lets the writer's `outbound_rx.recv`
        // resolve to `None` once the close frame is flushed.
        drop(prev.outbound);
        // Any /rpc waits owned by the previous tab can never be answered now.
        state.reject_all_pending("Browser reconnected");
        tracing::debug!(
            prev_id = prev.id,
            new_id = id,
            "browser connection replaced",
        );
    }

    let writer = tokio::spawn(async move {
        loop {
            tokio::select! {
                // `biased` so a close-replaced signal beats an in-flight
                // text frame: if both fire in the same poll, the close
                // frame goes first and the displaced tab learns the truth
                // before we tear down its mpsc.
                biased;
                _ = &mut close_replaced_rx => {
                    let _ = sink
                        .send(Message::Close(Some(CloseFrame {
                            code: WS_CLOSE_REPLACED,
                            reason: WS_CLOSE_REPLACED_REASON.into(),
                        })))
                        .await;
                    break;
                }
                msg = outbound_rx.recv() => match msg {
                    Some(text) => {
                        if sink.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                },
            }
        }
    });

    while let Some(frame) = stream.next().await {
        match frame {
            Ok(Message::Text(text)) => {
                handle_browser_text(&state, id, text.as_str()).await;
            }
            Ok(Message::Binary(_)) => {
                // Browser PWA only sends text frames; ignore binary.
            }
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
        }
    }

    state.clear_browser_if_matches(id).await;
    state.reject_all_pending("Browser disconnected");
    writer.abort();
    let _ = writer.await;
}

async fn handle_browser_text(state: &SharedState, id: ConnectionId, text: &str) {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(err) => {
            tracing::warn!(
                ?err,
                preview = %truncate(text, MALFORMED_LOG_PREVIEW_CHARS),
                "malformed browser message",
            );
            return;
        }
    };
    let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match kind {
        "register" => {
            // PWA-sent `token` is ignored: token issuance is owned by the
            // server so its lifecycle (rotation, expiry, audit) is in one
            // place. We push the issued value back over the same socket
            // as a `register-ack` frame; backward-compatible PWAs that
            // overwrite their local token from that frame use the new
            // value for subsequent `/rpc` calls. (Older PWAs that ignore
            // the frame keep their own token, which fails our bearer
            // check — they'd already be unable to authenticate after
            // any reconnect, so this is no regression.)
            if value.get("token").and_then(|t| t.as_str()).is_none() {
                tracing::warn!("register message missing 'token' field");
            }
            let server_token = uuid::Uuid::new_v4().to_string();
            state.set_token_for(id, server_token.clone()).await;
            push_register_ack(state, id, &server_token).await;
        }
        "response" => handle_response(state, value).await,
        "event" => {
            // Re-broadcast verbatim so `/events` subscribers see the
            // exact JSON the browser produced. No structural transform.
            state.broadcast_event(text);
        }
        other => tracing::debug!(message_type = %other, "unhandled browser message"),
    }
}

/// Resolve a pending `/rpc` waiter with the browser's response. The browser
/// frame shape mirrors pen-pwa's:
/// `{type:"response", id, ok, result?, error?, ...}`.
/// On `ok=false` (or any non-true value) we forward the `error` string;
/// otherwise we forward the whole object minus `type`/`id`.
async fn handle_response(state: &SharedState, value: serde_json::Value) {
    let Some(id) = value.get("id").and_then(|v| v.as_str()).map(String::from) else {
        tracing::warn!("response message missing 'id'");
        return;
    };
    let Some(tx) = state.take_pending(&id) else {
        tracing::debug!(id = %id, "response for unknown or already-resolved request");
        return;
    };
    // Default to failure on missing `ok`. Treating an absent flag as success
    // turned malformed `{type:"response", id, error:"..."}` frames (no `ok`)
    // into "success" payloads where the model would silently consume the
    // error string as data. Conservative default: if the browser didn't
    // affirm success, propagate failure.
    let ok = match value.get("ok").and_then(|v| v.as_bool()) {
        Some(b) => b,
        None => {
            tracing::warn!(id = %id, "response missing 'ok' field; treating as failure");
            false
        }
    };
    if ok {
        let mut payload = value;
        if let Some(obj) = payload.as_object_mut() {
            obj.remove("type");
            obj.remove("id");
        }
        let _ = tx.send(Ok(payload));
    } else {
        let err = value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("RPC failed")
            .to_string();
        let _ = tx.send(Err(err));
    }
}

/// Push a `register-ack` frame back to the browser tab whose connection
/// matches `id`. Backward-compatible: PWAs that read this frame switch
/// their local token to the server-issued value; PWAs that don't simply
/// keep using their own token and will fail subsequent bearer checks.
///
/// No-ops if the slot has already been replaced before this awaits the
/// browser RwLock — the new tab would set its own token via its own
/// register handshake.
async fn push_register_ack(state: &SharedState, id: ConnectionId, token: &str) {
    let payload = serde_json::json!({ "type": "register-ack", "token": token }).to_string();
    let guard = state.browser.read().await;
    if let Some(b) = guard.as_ref()
        && b.id == id
    {
        // Send error means the writer task already exited (replaced or
        // disconnected); nothing to do beyond log.
        if b.outbound.send(payload).is_err() {
            tracing::debug!(connection_id = id, "register-ack dropped: writer task gone");
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
