//! Integration tests for the Phase 1.1 pen-server surface.
//!
//! Each test binds an ephemeral port (port=0) to keep CI parallel-safe and
//! avoid colliding with a real pen-pwa instance on 9515.

use code_cli_pen_server::{PenServerConfig, serve};

fn ephemeral_config() -> PenServerConfig {
    PenServerConfig {
        port: 0,
        ..Default::default()
    }
}

#[tokio::test]
async fn health_returns_no_app_when_no_browser_registered() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let url = format!("{}/health", handle.url());
    let resp = reqwest::get(&url).await.expect("GET /health");
    assert_eq!(resp.status(), 200);

    let body: serde_json::Value = resp.json().await.expect("/health body should be JSON");
    assert_eq!(body["status"], "no_app");
    assert!(
        body.get("token").is_none() || body["token"].is_null(),
        "token must be absent (or null) when no browser is connected, got: {body}"
    );

    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn handle_url_uses_resolved_port_when_zero_was_requested() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");

    let port = handle.addr.port();
    assert_ne!(port, 0, "OS should have assigned a non-zero port");

    let url = handle.url();
    assert!(url.starts_with("http://127.0.0.1:"), "url: {url}");
    assert!(
        url.ends_with(&format!(":{port}")),
        "url: {url}, port: {port}"
    );

    handle.shutdown().await.expect("graceful shutdown");
}

#[tokio::test]
async fn shutdown_stops_accepting_new_connections() {
    let handle = serve(ephemeral_config()).await.expect("bind pen-server");
    let url = format!("{}/health", handle.url());

    // Sanity: server is up.
    let resp = reqwest::get(&url).await.expect("GET /health while up");
    assert_eq!(resp.status(), 200);

    handle.shutdown().await.expect("graceful shutdown");

    // After shutdown the listener is closed — connection attempt must fail.
    let after = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .expect("reqwest client")
        .get(&url)
        .send()
        .await;
    assert!(
        after.is_err(),
        "expected connection error after shutdown, got: {after:?}"
    );
}
