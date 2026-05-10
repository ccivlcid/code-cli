//! Integration tests for the Phase 1.3 `/rpc` surface.
//!
//! Strategy: spin up the pen-server on an ephemeral port, attach a fake
//! browser via tokio-tungstenite, and drive `/rpc` with a real reqwest
//! client so the full HTTP → WS → response path is exercised.

use std::time::{Duration, Instant};

use code_cli_pen_server::{PenServerConfig, PenServerHandle, serve};
use futures::stream::SplitStream;
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const TOKEN: &str = "rpc-test-token";

fn cfg(rpc_timeout: Duration) -> PenServerConfig {
    PenServerConfig {
        port: 0,
        rpc_timeout,
        ..Default::default()
    }
}

fn ws_url(handle: &PenServerHandle) -> String {
    let http = handle.url();
    let inner = http.strip_prefix("http://").unwrap_or(&http);
    format!("ws://{inner}/ws")
}

/// Connect a fake browser and send a `register` frame. Returns the live
/// WebSocket so the caller can drive responses.
///
/// The `_token` argument is preserved at the call sites but no longer
/// determines the bearer the server uses — `register` is now treated as
/// a registration *signal* and the server assigns its own UUID. We
/// simply wait for `/health` to expose any token (server-issued).
async fn connect_and_register(
    handle: &PenServerHandle,
    _token: &str,
) -> WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>> {
    let (mut ws, _) = connect_async(ws_url(handle)).await.expect("ws connect");
    let frame = json!({"type": "register", "token": _token});
    ws.send(Message::Text(frame.to_string().into()))
        .await
        .expect("send register");
    poll_until(handle, |b| {
        b["status"] == "ok" && b.get("token").is_some_and(|t| t.is_string())
    })
    .await;
    ws
}

/// Read the server-issued bearer token straight off `/health`. Tests
/// that need to exercise the `Authorization` header use this instead of
/// the literal token they handed to `connect_and_register`, since the
/// server replaces it with its own value.
async fn server_issued_token(handle: &PenServerHandle) -> String {
    let url = format!("{}/health", handle.url());
    let body: Value = reqwest::get(&url)
        .await
        .expect("GET /health")
        .json()
        .await
        .expect("/health JSON");
    body["token"]
        .as_str()
        .expect("token must be set after register")
        .to_string()
}

async fn poll_until<F>(handle: &PenServerHandle, predicate: F) -> Value
where
    F: Fn(&Value) -> bool,
{
    let url = format!("{}/health", handle.url());
    let deadline = Instant::now() + Duration::from_secs(2);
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
        if Instant::now() >= deadline {
            panic!("/health predicate never matched; last: {body}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Spawn an echo task that reads request frames from `stream` and pushes
/// matching response frames to `responder`. The echo is deliberately
/// minimal: it copies `args` straight into `result` so tests can verify
/// arbitrary payloads round-trip unchanged.
fn spawn_echo_responder(
    mut stream: SplitStream<WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>>,
    responder: mpsc::UnboundedSender<Value>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(Ok(msg)) = stream.next().await {
            if let Message::Text(text) = msg {
                let v: Value = match serde_json::from_str(text.as_str()) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if v["type"] == "request"
                    && let Some(id) = v["id"].as_str()
                {
                    let resp = json!({
                        "type": "response",
                        "id": id,
                        "ok": true,
                        "result": v.get("args").cloned().unwrap_or(Value::Null),
                    });
                    if responder.send(resp).is_err() {
                        break;
                    }
                }
            }
        }
    })
}

#[tokio::test]
async fn rpc_503_when_no_browser_connected() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth(TOKEN)
        .json(&json!({"command": "ping"}))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 503);

    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_401_with_wrong_bearer_token() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let _ws = connect_and_register(&handle, TOKEN).await;

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth("wrong-token")
        .json(&json!({"command": "ping"}))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 401);

    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_forwards_to_browser_and_returns_response_payload() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let ws = connect_and_register(&handle, TOKEN).await;
    let token = server_issued_token(&handle).await;
    let (mut sink, stream) = ws.split();

    let (resp_tx, mut resp_rx) = mpsc::unbounded_channel::<Value>();
    let echo = spawn_echo_responder(stream, resp_tx);

    // Pump responses from the echo task back through the WS sink in a
    // separate task so the request handler can await /rpc concurrently.
    let writer = tokio::spawn(async move {
        while let Some(resp) = resp_rx.recv().await {
            if sink
                .send(Message::Text(resp.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth(&token)
        .json(&json!({
            "command": "tool",
            "args": {"name": "render", "value": 42},
        }))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.expect("/rpc JSON");

    // Echo populates `result` with whatever was passed as `args`. The
    // server strips `type` and `id` before forwarding to the caller, so
    // those keys must be absent in the body.
    assert_eq!(body["result"]["name"], "render");
    assert_eq!(body["result"]["value"], 42);
    assert_eq!(body["ok"], true);
    assert!(body.get("type").is_none());
    assert!(body.get("id").is_none());

    echo.abort();
    writer.abort();
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_returns_502_when_browser_responds_with_error() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let ws = connect_and_register(&handle, TOKEN).await;
    let token = server_issued_token(&handle).await;
    let (mut sink, mut stream) = ws.split();

    let responder = tokio::spawn(async move {
        // Skip the server-pushed `register-ack` frame; we want the
        // RPC `request` frame that arrives next.
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).expect("parse req");
            if v["type"] == "register-ack" {
                continue;
            }
            let id = v["id"].as_str().expect("request id");
            let resp = json!({
                "type": "response",
                "id": id,
                "ok": false,
                "error": "tool blew up",
            });
            sink.send(Message::Text(resp.to_string().into()))
                .await
                .expect("send error response");
            break;
        }
    });

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth(&token)
        .json(&json!({"command": "tool"}))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 502);
    let body: Value = resp.json().await.expect("/rpc JSON");
    // PenError::BrowserError formats as "rpc error from browser: <reason>";
    // the original reason must remain visible to the caller.
    let err_str = body["error"].as_str().unwrap_or("");
    assert!(
        err_str.contains("tool blew up"),
        "browser error reason must propagate, got: {body}"
    );

    let _ = responder.await;
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_returns_504_when_browser_never_responds() {
    let handle = serve(cfg(Duration::from_millis(150))).await.expect("serve");
    // Browser is connected but ignores incoming requests entirely.
    let _ws = connect_and_register(&handle, TOKEN).await;
    let token = server_issued_token(&handle).await;

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth(&token)
        .json(&json!({"command": "slow"}))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 504);
    let body: Value = resp.json().await.expect("/rpc JSON");
    let err_str = body["error"].as_str().unwrap_or("");
    assert!(
        err_str.contains("timed out") || err_str.contains("timeout"),
        "expected timeout indicator in error, got: {body}"
    );

    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_returns_502_with_disconnect_reason_when_browser_drops_mid_request() {
    // Matches upstream pen-pwa: any /rpc failure surfaces as 502 with
    // the underlying reason in the body, including a mid-request disconnect.
    // We picked 503 only for the "no browser connected before the call" case;
    // a disconnect *during* a call is a gateway-level failure (502) carrying
    // the reject reason ("Browser disconnected").
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let ws = connect_and_register(&handle, TOKEN).await;
    let token = server_issued_token(&handle).await;
    let (sink, mut stream) = ws.split();

    // Read frames until we see the actual RPC `request` (skipping the
    // server's `register-ack` push), then drop the socket without
    // replying. Without the skip we'd drop on the ack and the test
    // would race the server's RPC dispatch.
    let drop_after_read = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "register-ack" {
                continue;
            }
            break;
        }
        drop(stream);
        drop(sink);
    });

    let resp = reqwest::Client::new()
        .post(format!("{}/rpc", handle.url()))
        .bearer_auth(&token)
        .json(&json!({"command": "abandon"}))
        .send()
        .await
        .expect("POST /rpc");
    assert_eq!(resp.status(), 502);
    let body: Value = resp.json().await.expect("/rpc JSON");
    let err = body["error"].as_str().unwrap_or("");
    assert!(
        err.to_lowercase().contains("disconnect") || err.to_lowercase().contains("reconnect"),
        "expected disconnect-related error, got: {body}"
    );

    let _ = drop_after_read.await;
    handle.shutdown().await.expect("shutdown");
}

/// Sequential `/rpc` calls against an in-process echo browser. This is
/// deliberately a black-box latency check, not a microbench — the goal is
/// to catch order-of-magnitude regressions (e.g. someone holds the browser
/// `RwLock` across `.await`, or re-parses the body twice).
///
/// The assertion threshold is generous (2 s for 50 calls) to keep CI
/// stable, but the average is logged on success so a 10× regression is
/// visible in the test output.
#[tokio::test]
async fn rpc_sequential_throughput_is_fast() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let ws = connect_and_register(&handle, TOKEN).await;
    let token = server_issued_token(&handle).await;
    let (mut sink, stream) = ws.split();

    let (resp_tx, mut resp_rx) = mpsc::unbounded_channel::<Value>();
    let echo = spawn_echo_responder(stream, resp_tx);
    let writer = tokio::spawn(async move {
        while let Some(resp) = resp_rx.recv().await {
            if sink
                .send(Message::Text(resp.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let client = reqwest::Client::new();
    let url = format!("{}/rpc", handle.url());
    let body = json!({"command": "tool", "args": {"x": 1}});

    // Warm up — first call eats one-time HTTP/connection setup.
    for _ in 0..3 {
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .expect("warmup");
        assert_eq!(resp.status(), 200);
    }

    const N: u32 = 50;
    let start = Instant::now();
    for _ in 0..N {
        let resp = client
            .post(&url)
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .expect("rpc");
        assert_eq!(resp.status(), 200);
    }
    let elapsed = start.elapsed();
    let per_call = elapsed / N;
    eprintln!("/rpc sequential: {N} calls in {elapsed:?}, avg {per_call:?}");

    assert!(
        elapsed < Duration::from_secs(2),
        "{N} sequential /rpc calls took {elapsed:?}; suspect a regression \
         (lock held across await? double JSON parse? blocking I/O?)"
    );

    echo.abort();
    writer.abort();
    handle.shutdown().await.expect("shutdown");
}
