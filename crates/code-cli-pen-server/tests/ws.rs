//! Integration tests for the Phase 1.2 WebSocket surface.
//!
//! Each test binds an ephemeral port and drives the server with a real
//! tungstenite client so we exercise the full axum WS upgrade path, not a
//! mocked stream.

use std::time::Duration;

use code_cli_pen_server::{PenServerConfig, PenServerHandle, serve};
use futures::SinkExt;
use serde_json::Value;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn ephemeral_config() -> PenServerConfig {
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

fn ws_root_url(handle: &PenServerHandle) -> String {
    let http = handle.url();
    let inner = http.strip_prefix("http://").unwrap_or(&http);
    format!("ws://{inner}/")
}

async fn fetch_health(handle: &PenServerHandle) -> Value {
    let url = format!("{}/health", handle.url());
    let resp = reqwest::get(&url)
        .await
        .expect("GET /health succeeds while server is up");
    assert_eq!(resp.status(), 200, "/health status");
    resp.json().await.expect("/health body is JSON")
}

/// Wait until `predicate(/health)` returns `true`, polling at short
/// intervals. Avoids flakiness from the tiny window between the WS reader
/// task observing a frame and the lock being committed back to `/health`.
async fn poll_health_until<F>(handle: &PenServerHandle, predicate: F) -> Value
where
    F: Fn(&Value) -> bool,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        let body = fetch_health(handle).await;
        if predicate(&body) {
            return body;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("/health never satisfied predicate; last body: {body}");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn ws_connect_promotes_health_status_to_ok_without_token() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let pre = fetch_health(&handle).await;
    assert_eq!(pre["status"], "no_app");

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws connect");

    let body = poll_health_until(&handle, |b| b["status"] == "ok").await;
    assert_eq!(body["status"], "ok");
    assert!(
        body.get("token").is_none() || body["token"].is_null(),
        "token must be absent before register, got: {body}"
    );

    // Be polite: close the WS before tearing down.
    let _ = ws.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn ws_register_promotes_health_with_server_issued_token() {
    // The server is now the authority for token issuance: whatever the
    // PWA sends in `register{token: ...}` is ignored and the server
    // assigns its own UUID. `/health` therefore reflects the server's
    // value, not the client-supplied one.
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws connect");

    ws.send(Message::Text(
        serde_json::json!({ "type": "register", "token": "client-supplied-token" })
            .to_string()
            .into(),
    ))
    .await
    .expect("send register");

    let body = poll_health_until(&handle, |b| {
        b["status"] == "ok" && b.get("token").is_some_and(|t| t.is_string())
    })
    .await;

    let issued = body["token"].as_str().expect("token is a string");
    assert_eq!(body["status"], "ok");
    assert_ne!(
        issued, "client-supplied-token",
        "server must replace the client-supplied token with its own value"
    );
    // UUID v4 string is 36 chars: 8-4-4-4-12 hex with dashes.
    assert_eq!(issued.len(), 36, "expected UUID-shaped token, got {issued}");
    assert_eq!(
        issued.matches('-').count(),
        4,
        "expected UUID-shaped token, got {issued}"
    );

    let _ = ws.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn ws_register_pushes_register_ack_with_issued_token() {
    // The server's `register` handler pushes a `register-ack` frame back
    // to the same socket so the PWA can adopt the server-issued token
    // for subsequent `/rpc` Authorization headers. Backward-compatible
    // PWAs read this; older ones simply keep their self-generated value
    // (and would later 401 on bearer-checked endpoints — an acceptable
    // forced-upgrade signal).
    use futures::StreamExt;

    let handle = serve(ephemeral_config()).await.expect("bind pen-server");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws connect");

    ws.send(Message::Text(
        serde_json::json!({ "type": "register", "token": "ignored-by-server" })
            .to_string()
            .into(),
    ))
    .await
    .expect("send register");

    // Pull frames off the socket until we see the register-ack.
    let mut got_ack: Option<String> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline && got_ack.is_none() {
        match tokio::time::timeout(Duration::from_millis(200), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let parsed: serde_json::Value =
                    serde_json::from_str(text.as_str()).expect("ack JSON");
                if parsed["type"] == "register-ack" {
                    got_ack = parsed["token"].as_str().map(|s| s.to_string());
                    break;
                }
            }
            Ok(Some(Ok(_))) => {} // ping/pong/binary — keep reading
            Ok(Some(Err(_))) | Ok(None) => break,
            Err(_) => continue, // keep polling
        }
    }
    let token = got_ack.expect("register-ack with token");
    assert_ne!(token, "ignored-by-server");
    assert_eq!(token.len(), 36, "issued token should be a UUID");

    // The same value must show up in /health, proving the ack and the
    // server-side state agree on what token is live.
    let body = poll_health_until(&handle, |b| b["token"].as_str() == Some(token.as_str())).await;
    assert_eq!(body["token"], token);

    let _ = ws.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn ws_disconnect_clears_browser_slot() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws connect");

    poll_health_until(&handle, |b| b["status"] == "ok").await;

    ws.close(None).await.expect("close ws");
    drop(ws);

    let body = poll_health_until(&handle, |b| b["status"] == "no_app").await;
    assert_eq!(body["status"], "no_app");
    assert!(body.get("token").is_none() || body["token"].is_null());

    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn ws_second_connection_replaces_first_and_resets_token() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let (mut first, _) = connect_async(ws_url(&handle)).await.expect("ws connect 1");
    first
        .send(Message::Text(
            serde_json::json!({"type": "register", "token": "ignored"})
                .to_string()
                .into(),
        ))
        .await
        .expect("first register");
    let first_body = poll_health_until(&handle, |b| {
        b["status"] == "ok" && b.get("token").is_some_and(|t| t.is_string())
    })
    .await;
    let first_token = first_body["token"]
        .as_str()
        .expect("first token")
        .to_string();

    let (mut second, _) = connect_async(ws_url(&handle)).await.expect("ws connect 2");
    // After the second connection takes the slot, the token resets to None
    // until the new tab sends its own register.
    poll_health_until(&handle, |b| {
        b["status"] == "ok" && (b.get("token").is_none() || b["token"].is_null())
    })
    .await;

    second
        .send(Message::Text(
            serde_json::json!({"type": "register", "token": "ignored-too"})
                .to_string()
                .into(),
        ))
        .await
        .expect("second register");
    let second_body = poll_health_until(&handle, |b| {
        b.get("token")
            .and_then(|t| t.as_str())
            .is_some_and(|t| t != first_token.as_str())
    })
    .await;
    let second_token = second_body["token"]
        .as_str()
        .expect("second token")
        .to_string();
    assert_ne!(first_token, second_token);

    // Even if the (already replaced) first connection now drops, the live
    // second connection must remain visible in /health.
    drop(first);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let body = fetch_health(&handle).await;
    assert_eq!(body["status"], "ok");
    assert_eq!(body["token"].as_str(), Some(second_token.as_str()));

    let _ = second.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}

/// When a second tab takes the slot, the displaced first tab must
/// receive a `Close { code: 4000, reason: "Replaced..." }` frame. The
/// PWA's `ws.onclose` skips its 2-second reconnect timer on code 4000,
/// so without this the displaced tab would loop reconnect → instant
/// replace → close. Regression for the upstream pen-pwa
/// `close(4000, 'Replaced by another browser')` parity gap.
#[tokio::test]
async fn ws_replaced_first_connection_receives_close_code_4000() {
    use futures::StreamExt;

    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let (mut first, _) = connect_async(ws_url(&handle)).await.expect("ws connect 1");
    first
        .send(Message::Text(
            serde_json::json!({"type": "register", "token": "ignored"})
                .to_string()
                .into(),
        ))
        .await
        .expect("first register");
    poll_health_until(&handle, |b| {
        b["status"] == "ok" && b.get("token").is_some_and(|t| t.is_string())
    })
    .await;

    // Second connection takes the slot — first should now receive a
    // Close frame with code 4000.
    let (_second, _) = connect_async(ws_url(&handle)).await.expect("ws connect 2");

    // Drain frames from `first` until we see Close (or stream ends).
    let close_frame = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match first.next().await {
                Some(Ok(Message::Close(frame))) => break frame,
                Some(Ok(_)) => continue, // ignore stray text/ping/pong
                Some(Err(_)) | None => break None,
            }
        }
    })
    .await
    .expect("close frame within 2s");

    let close_frame = close_frame.expect("server must include CloseFrame, not just bare Close");
    assert_eq!(
        close_frame.code,
        tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Library(4000),
        "displaced tab must close with application code 4000"
    );
    assert!(
        close_frame.reason.to_lowercase().contains("replaced"),
        "reason should mention 'replaced', got {:?}",
        close_frame.reason,
    );

    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn malformed_ws_message_does_not_crash_the_server() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws connect");

    // Garbage that isn't JSON.
    ws.send(Message::Text("not-json-at-all".into()))
        .await
        .expect("send garbage");
    // Valid JSON but missing 'type' / unknown 'type'.
    ws.send(Message::Text("{\"foo\": 1}".into()))
        .await
        .expect("send unknown");
    ws.send(Message::Text(
        serde_json::json!({"type": "register"}).to_string().into(),
    ))
    .await
    .expect("send register without token");

    // Server must still be responsive after the noise.
    ws.send(Message::Text(
        serde_json::json!({"type": "register", "token": "after-garbage"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send valid register");

    // Server replaces the PWA-supplied token with its own UUID; just
    // wait for *some* token to commit so we know the second register
    // wasn't dropped by the malformed-message handling.
    let body = poll_health_until(&handle, |b| b.get("token").is_some_and(|t| t.is_string())).await;
    assert!(body["token"].as_str().is_some_and(|t| !t.is_empty()));

    let _ = ws.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}

/// Regression — vendored pen-pwa opens its WebSocket against `/`,
/// inheriting the upstream pen-pwa shape. The Rust port routes WS
/// at `/ws`, so without a dual-purpose root handler the upgrade lands
/// on the static asset response and fails with `Unexpected response
/// code: 200`. Make sure root upgrades succeed and `/ws` still works.
#[tokio::test]
async fn ws_upgrade_at_root_path_succeeds_for_vendored_pwa() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let (mut ws, _) = connect_async(ws_root_url(&handle))
        .await
        .expect("ws connect at /");
    ws.send(Message::Text(
        serde_json::json!({"type": "register", "token": "root-token"})
            .to_string()
            .into(),
    ))
    .await
    .expect("send register");
    // The server now issues its own token; just verify the root-path
    // upgrade succeeded and registration committed *some* token.
    let body = poll_health_until(&handle, |b| {
        b["status"] == "ok" && b.get("token").is_some_and(|t| t.is_string())
    })
    .await;
    assert_eq!(body["status"], "ok");
    assert!(body["token"].as_str().is_some_and(|t| !t.is_empty()));

    let _ = ws.close(None).await;
    handle.shutdown().await.expect("graceful shutdown");
}
