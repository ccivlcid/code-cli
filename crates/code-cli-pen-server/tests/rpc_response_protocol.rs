//! Regression test for the protocol bug where a missing `ok` field on a
//! browser-issued response was treated as success, silently turning
//! error frames into "ok" payloads consumed by the model.

use std::time::Duration;

use code_cli_pen_server::{PenServerConfig, serve};
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn ephemeral_config() -> PenServerConfig {
    PenServerConfig {
        port: 0,
        rpc_timeout: Duration::from_secs(2),
        open_jsx_ack_timeout: Duration::from_millis(100),
        ..Default::default()
    }
}

#[tokio::test]
async fn missing_ok_field_is_treated_as_failure() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let ws_url = format!("ws://{}/ws", h.addr);

    // Connect a fake browser, register, and reflect the first /rpc as
    // a malformed response (no `ok`, just an `error` string).
    let (ws, _) = connect_async(&ws_url).await.expect("ws connect");
    let (mut tx, mut rx) = ws.split();
    tx.send(Message::Text(
        json!({"type": "register", "token": "tkn"})
            .to_string()
            .into(),
    ))
    .await
    .expect("register");

    // Mirror the request id back without an `ok` field.
    let echo = tokio::spawn(async move {
        while let Some(Ok(msg)) = rx.next().await {
            if let Message::Text(text) = msg {
                let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                if v.get("type").and_then(|t| t.as_str()) == Some("request") {
                    let id = v.get("id").and_then(|i| i.as_str()).unwrap().to_string();
                    let reply = json!({
                        "type": "response",
                        "id": id,
                        "error": "boom"
                    });
                    tx.send(Message::Text(reply.to_string().into())).await.ok();
                    break;
                }
            }
        }
    });

    // Give the WS register a moment to land in state.
    tokio::time::sleep(Duration::from_millis(50)).await;

    let result = h.rpc(json!({"command": "anything", "args": {}})).await;
    assert!(
        result.is_err(),
        "missing `ok` must propagate as error, got: {result:?}"
    );
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("boom") || err.contains("RPC failed"),
        "expected error to surface browser-reported reason, got: {err}"
    );

    let _ = echo.await;
    h.shutdown().await.expect("shutdown");
}
