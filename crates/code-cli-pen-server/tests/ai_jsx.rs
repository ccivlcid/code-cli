//! Integration tests for `/ai/open-jsx` and `/ai/save-jsx`.

use std::time::Duration;

use code_cli_pen_server::{PenServerConfig, PenServerHandle, serve};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

fn cfg(open_jsx_ack_timeout: Duration) -> PenServerConfig {
    PenServerConfig {
        port: 0,
        rpc_timeout: Duration::from_secs(5),
        open_jsx_ack_timeout,
        ..Default::default()
    }
}

fn ws_url(handle: &PenServerHandle) -> String {
    let http = handle.url();
    let inner = http.strip_prefix("http://").unwrap_or(&http);
    format!("ws://{inner}/ws")
}

async fn fixture_jsx(dir: &TempDir, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    tokio::fs::write(&path, body).await.expect("write fixture");
    path
}

#[tokio::test]
async fn open_jsx_400_when_path_field_missing() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["ok"], false);
    assert!(body["error"].as_str().unwrap_or("").contains("path"));
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_400_when_extension_is_not_jsx() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": "/abs/file.txt"}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.expect("json");
    assert!(body["error"].as_str().unwrap_or("").contains(".jsx"));
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_400_when_file_does_not_exist() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing.jsx");

    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": missing.display().to_string()}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.expect("json");
    assert!(body["error"].as_str().unwrap_or("").contains("read failed"));
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_503_when_no_browser_connected() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let path = fixture_jsx(&dir, "design.jsx", "<Frame/>").await;

    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": path.display().to_string()}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 503);
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_returns_root_id_when_browser_acks() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let path = fixture_jsx(&dir, "ack.jsx", "<Frame name=\"hi\"/>").await;

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type":"register","token":"t"}).to_string().into(),
    ))
    .await
    .unwrap();

    // Spawn a fake-browser task that responds to load-jsx with rootId.
    let task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = ws.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "command" && v["action"] == "load-jsx" {
                let id = v["id"].as_str().unwrap_or("");
                let resp = json!({
                    "type": "response",
                    "id": id,
                    "ok": true,
                    "result": {"rootId": "root-99"},
                });
                ws.send(Message::Text(resp.to_string().into()))
                    .await
                    .unwrap();
                break;
            }
        }
    });

    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": path.display().to_string()}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["ok"], true);
    assert_eq!(body["rootId"], "root-99");
    assert_eq!(body["bytes"], "<Frame name=\"hi\"/>".len());

    let _ = task.await;
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn open_jsx_returns_null_root_id_when_browser_stays_silent() {
    // Tight ack window so the test exits in well under a second.
    let handle = serve(cfg(Duration::from_millis(100))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let path = fixture_jsx(&dir, "silent.jsx", "<Frame/>").await;

    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type":"register","token":"t"}).to_string().into(),
    ))
    .await
    .unwrap();
    // Do NOT spawn a responder — browser ignores load-jsx.

    let resp = reqwest::Client::new()
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": path.display().to_string()}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["ok"], true);
    assert!(body["rootId"].is_null(), "expected null rootId, got {body}");

    drop(ws);
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_400_when_no_explicit_or_recorded_path() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let resp = reqwest::Client::new()
        .post(format!("{}/ai/save-jsx", handle.url()))
        .json(&json!({"content": "anything"}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.expect("json");
    assert!(body["error"].as_str().unwrap_or("").contains("bound"));
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_400_when_extension_not_jsx() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let resp = reqwest::Client::new()
        .post(format!("{}/ai/save-jsx", handle.url()))
        .json(&json!({"content": "x", "path": "/abs/a.txt"}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_400_without_content() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let resp = reqwest::Client::new()
        .post(format!("{}/ai/save-jsx", handle.url()))
        .json(&json!({"path": "/abs/a.jsx"}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 400);
    let body: Value = resp.json().await.expect("json");
    assert!(body["error"].as_str().unwrap_or("").contains("content"));
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_writes_to_explicit_path() {
    let handle = serve(cfg(Duration::from_millis(200))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("out.jsx");

    let resp = reqwest::Client::new()
        .post(format!("{}/ai/save-jsx", handle.url()))
        .json(&json!({"content": "<Frame/>", "path": path.display().to_string()}))
        .send()
        .await
        .expect("POST");
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["ok"], true);
    assert_eq!(body["bytes"], "<Frame/>".len());

    let written = tokio::fs::read_to_string(&path).await.expect("read");
    assert_eq!(written, "<Frame/>");
    handle.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn save_jsx_writes_to_recorded_path_after_open() {
    let handle = serve(cfg(Duration::from_secs(5))).await.expect("serve");
    let dir = TempDir::new().unwrap();
    let path = fixture_jsx(&dir, "doc.jsx", "<initial/>").await;

    // Connect a fake browser that acks load-jsx so /ai/open-jsx succeeds.
    let (mut ws, _) = connect_async(ws_url(&handle)).await.expect("ws");
    ws.send(Message::Text(
        json!({"type":"register","token":"t"}).to_string().into(),
    ))
    .await
    .unwrap();
    let task = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = ws.next().await {
            let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
            if v["type"] == "command" && v["action"] == "load-jsx" {
                let id = v["id"].as_str().unwrap_or("");
                let resp = json!({
                    "type": "response",
                    "id": id,
                    "ok": true,
                    "result": {"rootId": "r1"},
                });
                ws.send(Message::Text(resp.to_string().into()))
                    .await
                    .unwrap();
                break;
            }
        }
    });

    let client = reqwest::Client::new();
    let open = client
        .post(format!("{}/ai/open-jsx", handle.url()))
        .json(&json!({"path": path.display().to_string()}))
        .send()
        .await
        .expect("open");
    assert_eq!(open.status(), 200);

    // Save without a path — must hit the recorded path from open.
    let save = client
        .post(format!("{}/ai/save-jsx", handle.url()))
        .json(&json!({"content": "<updated/>"}))
        .send()
        .await
        .expect("save");
    assert_eq!(save.status(), 200);
    let body: Value = save.json().await.expect("json");
    assert_eq!(
        body["path"].as_str().unwrap_or(""),
        path.display().to_string()
    );

    let on_disk = tokio::fs::read_to_string(&path).await.expect("read");
    assert_eq!(on_disk, "<updated/>");

    let _ = task.await;
    handle.shutdown().await.expect("shutdown");
}
