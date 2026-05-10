//! Shared state held inside the running pen-server.
//!
//! Phase 1.4 surface:
//! - Single browser slot guarded by `RwLock` (id, outbound sender, token).
//! - Pending-RPC map (`std::sync::Mutex<HashMap>`). Sync mutex is
//!   intentional — entries are inserted on `/rpc` request, removed on the
//!   matching browser response, and the lock is never held across an
//!   `.await`. Sync mutexes have lower overhead than `tokio::Mutex` for
//!   such workloads.
//! - Recorded `.jsx` path + project root: written by `/ai/open-jsx`,
//!   read by `/ai/save-jsx` when the caller doesn't supply an explicit
//!   `path`. Mirrors upstream's `recordOpenedPath` / `getOpenedPath`.
//! - SSE event broadcaster: `tokio::sync::broadcast::Sender<String>`. The
//!   browser pushes `{type:"event", ...}` frames over WS; we re-broadcast
//!   them verbatim to all `/events` subscribers.
//! - `rpc_timeout` deadline used by `/rpc` and `open_jsx_ack_timeout` for
//!   `/ai/open-jsx`'s short ack window.
//!
//! `/health` reports `"ok"` the moment a WebSocket connection is established
//! and includes the token only after register — matching upstream
//! pen-pwa editor-server behaviour.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::sync::{Notify, RwLock, broadcast, mpsc, oneshot};

/// Stable identifier for a browser connection. Compared by the WS reader/
/// writer tasks to disambiguate "this connection got replaced" from "this
/// connection is still ours" without needing pointer equality across awaits.
pub(crate) type ConnectionId = u64;

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn next_connection_id() -> ConnectionId {
    NEXT_CONN_ID.fetch_add(1, Ordering::Relaxed)
}

/// Outcome of an RPC: either the browser's response payload (Value) or an
/// error string. The `String` arm carries either the browser's `error`
/// field or a synthetic disconnect/replace reason.
pub(crate) type PendingResult = Result<Value, String>;

/// Default `/rpc` deadline. Mirrors the upstream pen-pwa constant.
pub(crate) const DEFAULT_RPC_TIMEOUT: Duration = Duration::from_secs(30);

/// Default ack window for `/ai/open-jsx`'s `load-jsx` command. Upstream
/// uses 3 s and falls back to `rootId = null` past that.
pub(crate) const DEFAULT_OPEN_JSX_ACK_TIMEOUT: Duration = Duration::from_secs(3);

/// Capacity of the SSE broadcast channel. Slow subscribers fall behind by
/// at most this many messages before getting `Lagged`. The browser only
/// emits events at human-interaction rates, so a small buffer is plenty.
const EVENT_BROADCAST_CAPACITY: usize = 64;

/// Capacity of the token-change broadcast channel. Token rotates rarely
/// (once per WS register handshake) so a tiny buffer suffices.
const TOKEN_BROADCAST_CAPACITY: usize = 8;

/// Server-side shared state, owned by [`crate::PenServerHandle`].
pub struct SharedState {
    pub(crate) browser: RwLock<Option<BrowserConnection>>,
    /// Cached `<command> --version` results, keyed by command. Populated
    /// by the `/ai/acp/check` route so the dropdown doesn't fork a probe
    /// on every render.
    pub(crate) acp_cache: tokio::sync::Mutex<HashMap<String, bool>>,
    /// Pending `/rpc` calls (and `/ai/open-jsx` ack waits) keyed by request
    /// id. Sync `Mutex` because the lock is only acquired for an
    /// insert/remove (no `.await` while held).
    pub(crate) pending: Mutex<HashMap<String, oneshot::Sender<PendingResult>>>,
    /// Most recently bound `.jsx` path. `/ai/save-jsx` falls back to this
    /// when the caller doesn't pass an explicit `path`.
    pub(crate) recorded_jsx_path: RwLock<Option<PathBuf>>,
    /// Most recent `projectRoot` reported by `/ai/open-jsx`. Currently
    /// stored for parity with upstream; later phases (session log) will
    /// read from it.
    pub(crate) project_root: RwLock<Option<PathBuf>>,
    /// SSE broadcaster. Browser-issued `{type:"event", ...}` frames are
    /// re-broadcast verbatim; `/events` subscribers consume them.
    pub(crate) events: broadcast::Sender<String>,
    /// Token-change broadcaster. Fires every time the browser slot receives
    /// a fresh registration token via [`Self::set_token_for`]. Subscribers
    /// (e.g. the TUI's `/pen-edit` background task) use this to refresh
    /// long-lived bearer values like `CODE_CLI_PEN_TOKEN` env var without
    /// having to re-run the full prep pipeline. Lazy: a cold subscriber
    /// only sees tokens issued *after* it called `subscribe()`.
    pub(crate) token_changes: broadcast::Sender<String>,
    /// Edge-triggered signal fired by [`Self::set_token_for`] each time a
    /// browser tab finishes its `register` handshake (i.e. transitions to
    /// `/health.status == "ok"` *with* a token). Read by
    /// [`Self::wait_for_client_registered`] so the `/pen-edit` prep pipeline
    /// can wake up the moment the dashboard is usable instead of polling
    /// `/health` on a fixed interval.
    pub(crate) client_ready: Notify,
    /// Per-request deadline used by the `/rpc` handler.
    pub(crate) rpc_timeout: Duration,
    /// Short ack window for `/ai/open-jsx`'s `load-jsx` round-trip.
    pub(crate) open_jsx_ack_timeout: Duration,
}

impl Default for SharedState {
    fn default() -> Self {
        Self::new(DEFAULT_RPC_TIMEOUT, DEFAULT_OPEN_JSX_ACK_TIMEOUT)
    }
}

impl SharedState {
    pub(crate) fn new(rpc_timeout: Duration, open_jsx_ack_timeout: Duration) -> Self {
        let (events, _) = broadcast::channel(EVENT_BROADCAST_CAPACITY);
        let (token_changes, _) = broadcast::channel(TOKEN_BROADCAST_CAPACITY);
        Self {
            browser: RwLock::new(None),
            acp_cache: tokio::sync::Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            recorded_jsx_path: RwLock::new(None),
            project_root: RwLock::new(None),
            events,
            token_changes,
            client_ready: Notify::new(),
            rpc_timeout,
            open_jsx_ack_timeout,
        }
    }

    /// Subscribe to token rotation events. The receiver yields every token
    /// committed by [`Self::set_token_for`] *after* this call — past tokens
    /// are not replayed, since long-lived clients (the TUI prep pipeline)
    /// already capture the initial token via
    /// [`Self::wait_for_client_registered`].
    pub fn subscribe_token_changes(&self) -> broadcast::Receiver<String> {
        self.token_changes.subscribe()
    }

    /// Snapshot of the current `/health` payload.
    pub async fn health(&self) -> HealthStatus {
        let guard = self.browser.read().await;
        match guard.as_ref() {
            Some(b) => HealthStatus {
                status: "ok",
                token: b.token.clone(),
            },
            None => HealthStatus {
                status: "no_app",
                token: None,
            },
        }
    }

    /// Place a fresh browser connection in the slot, returning the previous
    /// occupant. The caller drops the returned connection's outbound sender
    /// so the displaced writer task exits — mirrors upstream's
    /// `close(4000, 'Replaced by another browser')`.
    pub(crate) async fn replace_browser(
        &self,
        new: BrowserConnection,
    ) -> Option<BrowserConnection> {
        let mut guard = self.browser.write().await;
        guard.replace(new)
    }

    /// Clear the slot only if the currently held connection has the given
    /// id. Prevents a stale `close` event from a replaced connection from
    /// disconnecting the live one (the race upstream guards via
    /// `if (browserWs === ws)`).
    pub(crate) async fn clear_browser_if_matches(&self, id: ConnectionId) {
        let mut guard = self.browser.write().await;
        if guard.as_ref().map(|b| b.id) == Some(id) {
            *guard = None;
        }
    }

    /// Record the registration token for the connection with the given id.
    /// No-ops if the slot has been replaced in the meantime.
    ///
    /// On a successful set, wakes any waiter on [`Self::client_ready`] so
    /// the `/pen-edit` prep pipeline can stop polling `/health` the moment
    /// the dashboard becomes usable. The notification is intentionally
    /// edge-triggered (no permit cached) — waiters arm `notified()` *before*
    /// they re-check state, so they don't need a cached permit.
    pub(crate) async fn set_token_for(&self, id: ConnectionId, token: String) {
        let mut guard = self.browser.write().await;
        let stored_token = if let Some(b) = guard.as_mut()
            && b.id == id
        {
            b.token = Some(token.clone());
            Some(token)
        } else {
            None
        };
        drop(guard);
        if let Some(t) = stored_token {
            self.client_ready.notify_waiters();
            // `send` returns Err only when there are zero subscribers,
            // which is fine — the next subscriber will catch the next
            // rotation. Cold-start case (TUI starts subscribing only
            // after `wait_for_client_registered` returns the first
            // token) is handled by callers reading the initial token
            // through that path.
            let _ = self.token_changes.send(t);
        }
    }

    /// Block until a browser tab finishes registering (i.e. `/health` would
    /// return `status:"ok"` with a token), or `timeout` elapses.
    ///
    /// Returns `Some(token)` on success, `None` on timeout. Internally
    /// arms a `Notify` waiter *before* checking current state, so a
    /// register that completes between the call and the await still wakes
    /// us up — no missed-wakeup race. After each notification we re-check
    /// state in case a stale connection got replaced and the new tab
    /// hasn't sent its register yet.
    pub async fn wait_for_client_registered(&self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        loop {
            let notified = self.client_ready.notified();
            tokio::pin!(notified);
            // Enable the waiter *before* the state read so any
            // `notify_waiters()` fired between the read and the `.await`
            // still wakes us. Without `enable()`, `Notify` only registers
            // on first poll, and the gap between read and poll is a
            // missed-wakeup window.
            notified.as_mut().enable();

            {
                let guard = self.browser.read().await;
                if let Some(b) = guard.as_ref()
                    && let Some(token) = b.token.as_ref()
                {
                    return Some(token.clone());
                }
            }

            let remaining = match deadline.checked_duration_since(Instant::now()) {
                Some(r) => r,
                None => return None,
            };
            if tokio::time::timeout(remaining, notified.as_mut())
                .await
                .is_err()
            {
                return None;
            }
            // Loop and re-check: the notification told us a register
            // happened, but a racing replace_browser could have wiped the
            // slot before we observed it.
        }
    }

    /// Register a pending RPC call. The matching browser response (or a
    /// disconnect / timeout) will resolve the corresponding `oneshot`.
    ///
    /// Cheap: a single `HashMap::insert` under a contended-only-by-other-RPC
    /// `std::sync::Mutex`. Never held across `.await`.
    pub(crate) fn insert_pending(&self, id: String, tx: oneshot::Sender<PendingResult>) {
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, tx);
        }
    }

    /// Remove a pending RPC call by id. Returns the sender so the caller
    /// can deliver a result; returns `None` when the id is unknown (already
    /// resolved, replaced, or never registered).
    pub(crate) fn take_pending(&self, id: &str) -> Option<oneshot::Sender<PendingResult>> {
        self.pending.lock().ok()?.remove(id)
    }

    /// Reject every pending RPC with the given reason. Used when the
    /// browser disconnects or is replaced — mirrors upstream's
    /// `rejectAllPending('Browser reconnected' | 'Browser disconnected')`.
    pub(crate) fn reject_all_pending(&self, reason: &str) {
        let Ok(mut map) = self.pending.lock() else {
            return;
        };
        for (_, tx) in map.drain() {
            let _ = tx.send(Err(reason.to_string()));
        }
    }

    /// Remember the most recently opened `.jsx` path so `/ai/save-jsx`
    /// can save without an explicit path being passed in the body.
    pub(crate) async fn record_jsx_path(&self, path: PathBuf) {
        *self.recorded_jsx_path.write().await = Some(path);
    }

    pub(crate) async fn recorded_jsx_path(&self) -> Option<PathBuf> {
        self.recorded_jsx_path.read().await.clone()
    }

    pub(crate) async fn record_project_root(&self, root: PathBuf) {
        *self.project_root.write().await = Some(root);
    }

    /// Re-broadcast a browser-issued `{type:"event"}` frame to all `/events`
    /// SSE subscribers. `send` returns `Err` only when there are no
    /// subscribers — that's expected and discarded.
    pub(crate) fn broadcast_event(&self, frame: &str) {
        let _ = self.events.send(frame.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_status_starts_as_no_app() {
        let state = SharedState::default();
        let h = state.health().await;
        assert_eq!(h.status, "no_app");
        assert!(h.token.is_none());
    }

    #[tokio::test]
    async fn replace_browser_returns_previous_occupant() {
        let state = SharedState::default();
        let (tx1, _) = mpsc::unbounded_channel::<String>();
        let prev = state
            .replace_browser(BrowserConnection {
                id: 1,
                token: None,
                outbound: tx1,
                close_replaced: None,
            })
            .await;
        assert!(prev.is_none(), "first insert returns None");

        let (tx2, _) = mpsc::unbounded_channel::<String>();
        let prev = state
            .replace_browser(BrowserConnection {
                id: 2,
                token: None,
                outbound: tx2,
                close_replaced: None,
            })
            .await;
        let prev = prev.expect("second replace returns the displaced browser");
        assert_eq!(prev.id, 1);
    }

    #[tokio::test]
    async fn clear_browser_only_removes_matching_id() {
        let state = SharedState::default();
        let (tx, _) = mpsc::unbounded_channel::<String>();
        let _ = state
            .replace_browser(BrowserConnection {
                id: 7,
                token: None,
                outbound: tx,
                close_replaced: None,
            })
            .await;
        // A late `close` event from a previous (id=99) connection must
        // NOT clear the live id=7 slot.
        state.clear_browser_if_matches(99).await;
        assert!(state.browser.read().await.is_some());
        // Matching id does clear.
        state.clear_browser_if_matches(7).await;
        assert!(state.browser.read().await.is_none());
    }

    #[tokio::test]
    async fn pending_insert_take_round_trip() {
        let state = SharedState::default();
        let (tx, rx) = oneshot::channel::<PendingResult>();
        state.insert_pending("abc".into(), tx);
        let taken = state.take_pending("abc").expect("present");
        let _ = taken.send(Ok(serde_json::json!({"ok": true})));
        let got = rx.await.expect("recv").expect("ok");
        assert_eq!(got["ok"], true);
        assert!(state.take_pending("abc").is_none(), "second take is empty");
    }

    #[tokio::test]
    async fn reject_all_pending_drains_and_errors_every_waiter() {
        let state = SharedState::default();
        let (tx_a, rx_a) = oneshot::channel::<PendingResult>();
        let (tx_b, rx_b) = oneshot::channel::<PendingResult>();
        state.insert_pending("a".into(), tx_a);
        state.insert_pending("b".into(), tx_b);
        state.reject_all_pending("Browser disconnected");
        let a = rx_a.await.expect("recv a").expect_err("err a");
        let b = rx_b.await.expect("recv b").expect_err("err b");
        assert_eq!(a, "Browser disconnected");
        assert_eq!(b, "Browser disconnected");
        assert!(state.take_pending("a").is_none());
        assert!(state.take_pending("b").is_none());
    }

    #[tokio::test]
    async fn record_jsx_path_round_trip() {
        let state = SharedState::default();
        assert!(state.recorded_jsx_path().await.is_none());
        let p = std::path::PathBuf::from("/abs/file.jsx");
        state.record_jsx_path(p.clone()).await;
        assert_eq!(state.recorded_jsx_path().await.as_ref(), Some(&p));
    }

    /// Verifies the pipeline that `/events` and the WS handler depend on:
    /// a frame pushed via `broadcast_event` reaches every subscriber that
    /// called `events.subscribe()` first.
    ///
    /// This is the in-process counterpart of the ignored
    /// `sse_subscribers_receive_browser_event_frames` integration test —
    /// it covers the broadcast logic without going through HTTP/SSE.
    #[tokio::test]
    async fn broadcast_event_reaches_subscribed_receivers() {
        let state = SharedState::default();
        let mut rx1 = state.events.subscribe();
        let mut rx2 = state.events.subscribe();
        state.broadcast_event(r#"{"type":"event","event":"ai:prompt"}"#);
        let m1 = rx1.recv().await.expect("rx1 recv");
        let m2 = rx2.recv().await.expect("rx2 recv");
        assert!(m1.contains("ai:prompt"));
        assert_eq!(m1, m2);
    }

    /// Verifies the push contract `/pen-edit` relies on: setting the token
    /// for a registered connection wakes a waiter on
    /// `wait_for_client_registered`, and the waiter receives the same
    /// token. Covers the canonical happy path — register fires *after* the
    /// waiter is parked.
    #[tokio::test]
    async fn wait_for_client_registered_wakes_on_register() {
        let state = std::sync::Arc::new(SharedState::default());
        let (tx, _) = mpsc::unbounded_channel::<String>();
        let _ = state
            .replace_browser(BrowserConnection {
                id: 1,
                token: None,
                outbound: tx,
                close_replaced: None,
            })
            .await;

        let waiter_state = state.clone();
        let waiter = tokio::spawn(async move {
            waiter_state
                .wait_for_client_registered(Duration::from_secs(2))
                .await
        });

        // Yield once so the waiter has a chance to park before we set.
        tokio::task::yield_now().await;
        state.set_token_for(1, "tok-xyz".to_string()).await;

        let token = waiter.await.expect("join").expect("token returned");
        assert_eq!(token, "tok-xyz");
    }

    /// Token already present at call time → return immediately without
    /// waiting for any notification (the function arms its waiter *before*
    /// the state read, so a token set "in the past" is observed via the
    /// initial state check, not via a missed-wakeup race).
    #[tokio::test]
    async fn wait_for_client_registered_returns_existing_token_immediately() {
        let state = SharedState::default();
        let (tx, _) = mpsc::unbounded_channel::<String>();
        let _ = state
            .replace_browser(BrowserConnection {
                id: 5,
                token: None,
                outbound: tx,
                close_replaced: None,
            })
            .await;
        state.set_token_for(5, "already-here".to_string()).await;

        // Tight timeout: if the function were waiting on a fresh notify
        // instead of observing existing state, this would time out.
        let token = state
            .wait_for_client_registered(Duration::from_millis(10))
            .await
            .expect("immediate return");
        assert_eq!(token, "already-here");
    }

    /// No registration in the timeout window → return `None`.
    #[tokio::test]
    async fn wait_for_client_registered_times_out_when_no_register() {
        let state = SharedState::default();
        let result = state
            .wait_for_client_registered(Duration::from_millis(50))
            .await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn broadcast_event_with_no_subscribers_is_a_noop() {
        let state = SharedState::default();
        // No subscribers — must not panic, must not deadlock.
        state.broadcast_event("anything");
        // Subsequent subscribers should NOT receive the prior message
        // (broadcast::Receiver only sees post-subscribe traffic).
        let mut rx = state.events.subscribe();
        state.broadcast_event("after");
        let m = rx.recv().await.expect("recv");
        assert_eq!(m, "after");
    }
}

/// Browser tab registration. The `outbound` sender is consumed by the WS
/// writer task; the `Pen` tool (Phase 1.3) will push frames here without
/// touching socket I/O directly.
#[derive(Debug)]
pub(crate) struct BrowserConnection {
    pub(crate) id: ConnectionId,
    pub(crate) token: Option<String>,
    pub(crate) outbound: mpsc::UnboundedSender<String>,
    /// Fired by [`SharedState::replace_browser`] when this connection is
    /// displaced by a newer tab — the WS writer task races on this and,
    /// when notified, sends a `Close { code: 4000, reason: "Replaced..." }`
    /// frame so the displaced PWA tab's `ws.onclose` handler skips its
    /// 2-second reconnect timer (mirrors upstream pen-pwa's
    /// editor-server behavior). `None` after the close has been signaled
    /// or after a non-replace teardown.
    pub(crate) close_replaced: Option<oneshot::Sender<()>>,
}

/// Mirrors the JSON shape the pen-pwa dashboard expects from
/// `GET /health`. `token` is omitted (rather than `null`) when no token is
/// available — matching the upstream TypeScript implementation.
#[derive(Debug, Serialize)]
pub struct HealthStatus {
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}
