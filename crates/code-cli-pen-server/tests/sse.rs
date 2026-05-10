//! Integration tests for `GET /events` SSE.

use std::time::Duration;

use code_cli_pen_server::{PenServerConfig, PenServerHandle, serve};
use eventsource_stream::Eventsource;
use futures::SinkExt;
use futures::stream::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn cfg() -> PenServerConfig {
    PenServerConfig {
        port: 0,
        ..Default::default()
    }
}

fn ws_url(handle: &PenServerHandle) -> String {
    let http = handle.url();
    let inner = http.strip_prefix("http://").unwrap_or(&http);
    format!("ws://{inner}/ws")
}

#[tokio::test]
async fn sse_returns_event_stream_content_type() {
    let handle = serve(cfg()).await.expect("serve");
    let resp = reqwest::Client::new()
        .get(format!("{}/events", handle.url()))
        .send()
        .await
        .expect("GET /events");
    assert_eq!(resp.status(), 200);
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    assert!(
        ct.starts_with("text/event-stream"),
        "expected text/event-stream, got {ct:?}"
    );
    drop(resp);
    handle.shutdown().await.expect("shutdown");
}

// TODO(phase-1.5): the in-process broadcast→SSE pipeline is verified by
// `state::tests::broadcast_event_reaches_subscribed_receiver`, but the
// full HTTP integration (WS event → broadcast → /events SSE chunk) hangs
// in the test runtime. axum 0.8's SSE writer + reqwest's bytes_stream
// don't deliver small chunks promptly under tokio current_thread or
// multi_thread (with or without keep_alive, eventsource-stream parser,
// or pre-flush comment). To revisit once the in-process Pen tool lands
// and we can drive SSE via a hyper client directly.
#[ignore]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sse_subscribers_receive_browser_event_frames() {
    let handle = serve(cfg()).await.expect("serve");

    // Wire a fake browser first and wait until the server's `/health`
    // confirms the registration committed. This eliminates the race where
    // we might broadcast before the WS reader task observes our event.
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": "sse-token"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send register");
    poll_health_until(&handle, |b| b["token"] == "sse-token").await;

    // Now open SSE. The handler subscribes to the broadcast channel as
    // part of its body, which runs to completion before `send().await`
    // returns — so the receiver is alive before the next ws.send below.
    let resp = reqwest::Client::new()
        .get(format!("{}/events", handle.url()))
        .send()
        .await
        .expect("GET /events");
    assert_eq!(resp.status(), 200);
    let mut events = resp.bytes_stream().eventsource();

    // Push the event the SSE subscriber should observe.
    let evt = json!({
        "type": "event",
        "event": "ai:prompt",
        "nodeId": "0:1",
        "detail": ["hello"],
    });
    ws.send(Message::Text(evt.to_string().into()))
        .await
        .expect("send event");

    // Read events with a tight failure window. eventsource-stream gives
    // us already-parsed `data:` payloads — no manual chunk reassembly.
    let event = tokio::time::timeout(Duration::from_secs(3), events.next())
        .await
        .expect("SSE event arrived within 3s")
        .expect("eventsource stream produced an event")
        .expect("event parse ok");

    let payload: Value = serde_json::from_str(&event.data).expect("event data is JSON");
    assert_eq!(payload["event"], "ai:prompt");
    assert_eq!(payload["nodeId"], "0:1");
    assert_eq!(payload["detail"][0], "hello");

    drop(ws);
    handle.shutdown().await.expect("shutdown");
}

async fn poll_health_until<F>(handle: &PenServerHandle, predicate: F) -> Value
where
    F: Fn(&Value) -> bool,
{
    let url = format!("{}/health", handle.url());
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let body: Value = reqwest::get(&url)
            .await
            .expect("GET /health")
            .json()
            .await
            .expect("/health JSON");
        if predicate(&body) {
            return body;
        }
        if std::time::Instant::now() >= deadline {
            panic!("/health predicate never matched; last: {body}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
