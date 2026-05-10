//! `GET /events` — Server-Sent Events stream that re-broadcasts browser
//! `{type:"event", ...}` frames to any AI-side subscriber.
//!
//! Backed by `tokio::sync::broadcast` so multiple subscribers can each
//! receive the same stream concurrently, and a slow subscriber can fall
//! behind without blocking the others (it gets a `Lagged` notice and we
//! quietly resync on the next message).

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use async_stream::stream;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use tokio::sync::broadcast::error::RecvError;

use crate::state::SharedState;

/// Server-Sent Events handler. Returns an indefinite stream that yields a
/// `data:`-framed message for every browser-issued event.
///
/// The broadcast subscription is created BEFORE the stream is constructed
/// (i.e. inside the handler body, not lazily at first poll). Without that,
/// any browser event broadcast in the window between the client receiving
/// `200 OK` and the stream being polled the first time would be lost —
/// `tokio::sync::broadcast::Receiver` only sees messages sent after its
/// `subscribe()` call.
pub(crate) async fn events(
    State(state): State<Arc<SharedState>>,
) -> Sse<impl futures::Stream<Item = Result<Event, Infallible>>> {
    let mut rx = state.events.subscribe();
    let s = stream! {
        // Issue an immediate `:ready` comment line so axum flushes
        // response headers AND first chunk to the client before any
        // browser event arrives. Without this, axum's body writer
        // batches small chunks and a single small data event can sit
        // unflushed for tens of seconds in tests.
        yield Ok(Event::default().comment("ready"));
        loop {
            match rx.recv().await {
                Ok(payload) => yield Ok(Event::default().data(payload)),
                Err(RecvError::Lagged(skipped)) => {
                    tracing::warn!(
                        skipped,
                        "SSE subscriber lagged; resuming from latest event",
                    );
                    continue;
                }
                Err(RecvError::Closed) => break,
            }
        }
    };
    Sse::new(s).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}
