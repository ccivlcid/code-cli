//! Integration tests for the in-process API exposed on
//! [`PenServerHandle`] (Phase 1.5).
//!
//! The `Pen` tool will drive the pen-server through these methods rather
//! than HTTP, so the surface needs the same coverage as the HTTP layer:
//! happy path, browser disconnect, browser-reported error, timeout, no
//! browser, path validation.

use std::time::Duration;

use code_cli_pen_server::error::PenError;
use code_cli_pen_server::{PenServerConfig, PenServerHandle, serve};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const TOKEN: &str = "in-process-token";

fn cfg(rpc_timeout: Duration, open_jsx_ack_timeout: Duration) -> PenServerConfig {
    PenServerConfig {
        port: 0,
        rpc_timeout,
        open_jsx_ack_timeout,
        ..Default::default()
    }
}

fn ws_url(handle: &PenServerHandle) -> String {
    let http = handle.url();
    let inner = http.strip_prefix("http://").unwrap_or(&http);
    format!("ws://{inner}/ws")
}

/// Wait until the server has issued *some* bearer token for the
/// registered browser. The `_token` argument is kept to preserve call
/// sites verbatim; it's now unused because the server replaces any
/// PWA-supplied token with its own UUID v4 on `register` (see
/// `ws.rs::handle_browser_text` and `state::set_token_for`). Callers
/// only need to know "registration completed" — they don't actually
/// inspect the literal value.
async fn wait_until_token_committed(handle: &PenServerHandle, _token: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let h = handle.health().await;
        if h.token.is_some() {
            return;
        }
        if std::time::Instant::now() >= deadline {
            panic!("token never committed; latest: {h:?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn rpc_returns_not_connected_when_no_browser() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let err = handle
        .rpc(json!({"command": "render"}))
        .await
        .expect_err("must fail");
    assert!(matches!(err, PenError::NotConnected), "got {err:?}");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_returns_invalid_body_when_not_a_json_object() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    let err = handle
        .rpc(json!("not an object"))
        .await
        .expect_err("must fail");
    assert!(matches!(err, PenError::InvalidBody(_)), "got {err:?}");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_round_trips_browser_response() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    let (mut sink, mut stream) = ws.split();
    // Echo any request right back as a successful response, copying args
    // into result so the test can verify payload integrity end-to-end.
    let echo = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "request"
                && let Some(id) = v["id"].as_str()
            {
                let resp = json!({
                    "type": "response",
                    "id": id,
                    "ok": true,
                    "result": v.get("args").cloned().unwrap_or(Value::Null),
                });
                if sink
                    .send(Message::Text(resp.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
    });

    let result = handle
        .rpc(json!({"command": "render", "args": {"v": 1}}))
        .await
        .expect("rpc ok");
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["v"], 1);

    echo.abort();
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_surfaces_browser_error_response_as_browser_error_variant() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    let (mut sink, mut stream) = ws.split();
    let task = tokio::spawn(async move {
        // The server pushes a `register-ack` frame back on every
        // register handshake; ignore it and wait for the RPC `request`
        // frame that follows. Without this skip, the test would treat
        // the ack as the RPC body, never reply, and the rpc() call
        // would surface the disconnect instead of the BrowserError we
        // want to assert on.
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "register-ack" {
                continue;
            }
            let id = v["id"].as_str().unwrap_or("");
            let resp = json!({
                "type": "response",
                "id": id,
                "ok": false,
                "error": "tool blew up",
            });
            sink.send(Message::Text(resp.to_string().into()))
                .await
                .expect("send err response");
            break;
        }
    });

    let err = handle
        .rpc(json!({"command": "tool"}))
        .await
        .expect_err("must error");
    let PenError::BrowserError(msg) = err else {
        panic!("expected BrowserError, got {err:?}");
    };
    assert_eq!(msg, "tool blew up");

    let _ = task.await;
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn rpc_returns_timeout_when_browser_is_silent() {
    let handle = serve(cfg(Duration::from_millis(100), Duration::from_secs(3)))
        .await
        .expect("serve");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    let err = handle
        .rpc(json!({"command": "slow"}))
        .await
        .expect_err("must error");
    assert!(matches!(err, PenError::Timeout { .. }), "got {err:?}");
    drop(ws);
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_returns_invalid_path_for_non_jsx_extension() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let err = handle
        .open_jsx("/abs/not.txt", None, None, None)
        .await
        .expect_err("must error");
    assert!(matches!(err, PenError::InvalidPath(_)), "got {err:?}");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_then_save_jsx_uses_recorded_path() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(5)))
        .await
        .expect("serve");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("doc.jsx");
    tokio::fs::write(&path, "<initial/>").await.expect("write");

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    // Fake browser acks load-jsx with a rootId.
    let (mut sink, mut stream) = ws.split();
    let task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "command" && v["action"] == "load-jsx" {
                let id = v["id"].as_str().unwrap_or("");
                let resp = json!({
                    "type": "response",
                    "id": id,
                    "ok": true,
                    "result": {"rootId": "rid-42"},
                });
                sink.send(Message::Text(resp.to_string().into()))
                    .await
                    .expect("ack");
                break;
            }
        }
    });

    let opened = handle
        .open_jsx(&path.display().to_string(), None, None, None)
        .await
        .expect("open_jsx ok");
    assert_eq!(opened.root_id.as_deref(), Some("rid-42"));
    assert_eq!(opened.bytes, "<initial/>".len());

    // Save without a path — must hit the recorded path.
    let saved = handle
        .save_jsx("<updated/>", None, None)
        .await
        .expect("save_jsx");
    assert_eq!(saved.path, opened.path);
    assert_eq!(saved.bytes, "<updated/>".len());
    let on_disk = tokio::fs::read_to_string(&path).await.expect("read");
    assert_eq!(on_disk, "<updated/>");

    let _ = task.await;
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_rejects_non_jsx_explicit_path() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let err = handle
        .save_jsx("anything", Some("/abs/not.txt"), None)
        .await
        .expect_err("must error");
    assert!(matches!(err, PenError::InvalidPath(_)), "got {err:?}");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_without_recorded_path_returns_invalid_path() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let err = handle
        .save_jsx("<x/>", None, None)
        .await
        .expect_err("must error");
    let PenError::InvalidPath(msg) = err else {
        panic!("expected InvalidPath, got {err:?}");
    };
    assert!(msg.contains("bound"), "msg: {msg}");
    handle.shutdown().await.expect("shutdown");
}

/// Deferred-save mode (the `/pen-edit` prep pipeline contract): when the
/// `.jsx` does not yet exist on disk, `open_jsx` must fall back to
/// `initial_content` as the document seed, send that to the dashboard,
/// and *not* create the file. The disk write happens only on the first
/// `save_jsx`.
#[tokio::test]
async fn open_jsx_uses_initial_content_when_file_missing_and_defers_disk_write() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(5)))
        .await
        .expect("serve");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("new.jsx");
    assert!(!path.exists(), "precondition: file must not exist");

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    // Capture the load-jsx frame so we can assert it carries the seed.
    let (mut sink, mut stream) = ws.split();
    let captured_content: std::sync::Arc<tokio::sync::Mutex<Option<String>>> =
        std::sync::Arc::new(tokio::sync::Mutex::new(None));
    let cap = captured_content.clone();
    let task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = stream.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "command" && v["action"] == "load-jsx" {
                let id = v["id"].as_str().unwrap_or("");
                if let Some(c) = v["content"].as_str() {
                    *cap.lock().await = Some(c.to_string());
                }
                let resp = json!({
                    "type": "response",
                    "id": id,
                    "ok": true,
                    "result": {"rootId": "rid-deferred"},
                });
                sink.send(Message::Text(resp.to_string().into()))
                    .await
                    .expect("ack");
                break;
            }
        }
    });

    let seed = "<deferred-skeleton/>";
    let opened = handle
        .open_jsx(&path.display().to_string(), None, None, Some(seed))
        .await
        .expect("open_jsx ok");
    assert_eq!(opened.root_id.as_deref(), Some("rid-deferred"));
    assert_eq!(opened.bytes, seed.len());
    assert!(
        !path.exists(),
        "open_jsx must not create the file in deferred-save mode"
    );
    assert_eq!(
        captured_content.lock().await.as_deref(),
        Some(seed),
        "dashboard load-jsx must carry the seed verbatim"
    );

    // First save_jsx materialises the file.
    let saved = handle
        .save_jsx("<materialised/>", None, None)
        .await
        .expect("save_jsx");
    assert_eq!(saved.path, opened.path);
    let on_disk = tokio::fs::read_to_string(&path).await.expect("read");
    assert_eq!(on_disk, "<materialised/>");

    let _ = task.await;
    handle.shutdown().await.expect("shutdown");
}

/// When `initial_content` is `None` (HTTP `/ai/open-jsx` legacy path)
/// and the file doesn't exist, the call must fail with `Read` so the
/// caller surfaces a clear error instead of silently binding an empty
/// document.
#[tokio::test]
async fn open_jsx_without_initial_content_errors_when_file_missing() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing.jsx");
    let err = handle
        .open_jsx(&missing.display().to_string(), None, None, None)
        .await
        .expect_err("must error");
    assert!(matches!(err, PenError::Read(_)), "got {err:?}");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn subscribe_events_receives_browser_event_frames() {
    let handle = serve(cfg(Duration::from_secs(5), Duration::from_secs(3)))
        .await
        .expect("serve");
    let mut rx = handle.subscribe_events();

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type": "register", "token": TOKEN})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");
    wait_until_token_committed(&handle, TOKEN).await;

    let evt = json!({"type": "event", "event": "ai:prompt", "nodeId": "0:1"});
    ws.send(Message::Text(evt.to_string().into()))
        .await
        .expect("send event");

    let received = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("event arrived")
        .expect("recv ok");
    let parsed: Value = serde_json::from_str(&received).expect("event JSON");
    assert_eq!(parsed["event"], "ai:prompt");
    assert_eq!(parsed["nodeId"], "0:1");

    drop(ws);
    handle.shutdown().await.expect("shutdown");
}
