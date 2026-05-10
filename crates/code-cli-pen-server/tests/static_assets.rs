//! Integration tests for the embedded pen-pwa PWA bundle served
//! out of `code-cli-pen-server`. The bundle is materialised by `build.rs`,
//! so these run against whatever `npm/pen-pwa/dist/` was vendored at
//! compile time (or the missing-bundle stub when the dist is absent).

use std::time::Duration;

use code_cli_pen_server::{PenServerConfig, serve};
use reqwest::header;

fn ephemeral_config() -> PenServerConfig {
    PenServerConfig {
        port: 0,
        rpc_timeout: Duration::from_millis(200),
        open_jsx_ack_timeout: Duration::from_millis(100),
        ..Default::default()
    }
}

#[tokio::test]
async fn root_serves_pwa_index_html() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let url = h.url();
    let resp = reqwest::get(&url).await.expect("GET /");
    assert_eq!(resp.status(), 200);
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        ctype.starts_with("text/html"),
        "expected text/html, got {ctype}"
    );
    let cache = resp
        .headers()
        .get(header::CACHE_CONTROL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(cache, "no-cache", "PWA shell must be no-cache");
    let body = resp.text().await.expect("body");
    let lower = body.to_ascii_lowercase();
    assert!(
        lower.contains("<!doctype html>") || lower.contains("<html"),
        "body did not look like html: {}",
        &body[..body.len().min(200)]
    );
    h.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn unknown_path_falls_back_to_index_for_spa_routing() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let url = format!("{}/route/that/does/not/exist", h.url());
    let resp = reqwest::get(&url).await.expect("GET unknown");
    assert_eq!(resp.status(), 200, "SPA fallback should be 200, not 404");
    let ctype = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        ctype.starts_with("text/html"),
        "fallback must be html, got {ctype}"
    );
    h.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn brotli_variant_served_when_client_accepts_it() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let client = reqwest::Client::builder()
        // Disable reqwest's automatic decompression so we can read the
        // raw Content-Encoding back without it being unwrapped first.
        .no_brotli()
        .build()
        .expect("client");
    let resp = client
        .get(h.url())
        .header(header::ACCEPT_ENCODING, "br")
        .send()
        .await
        .expect("GET / with br");
    assert_eq!(resp.status(), 200);
    let enc = resp
        .headers()
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    // index.html is small enough that build.rs may skip compression for
    // it (COMPRESS_MIN_BYTES = 256). Accept either `br` or no encoding,
    // but assert Vary is present whenever encoding was applied.
    if enc == "br" {
        let vary = resp
            .headers()
            .get(header::VARY)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            vary.contains("Accept-Encoding"),
            "Vary must include Accept-Encoding when serving br"
        );
    }
    h.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn raw_bytes_returned_when_client_does_not_advertise_brotli() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let client = reqwest::Client::builder()
        .no_brotli()
        .no_gzip()
        .no_deflate()
        .build()
        .expect("client");
    let resp = client
        .get(h.url())
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .expect("GET /");
    assert_eq!(resp.status(), 200);
    let enc = resp
        .headers()
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(enc, "", "should NOT serve brotli when client didn't ask");
    h.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn health_endpoint_still_works_after_static_routes_registered() {
    let h = serve(ephemeral_config()).await.expect("serve");
    let url = format!("{}/health", h.url());
    let resp = reqwest::get(&url).await.expect("GET /health");
    assert_eq!(resp.status(), 200);
    let body: serde_json::Value = resp.json().await.expect("json body");
    assert_eq!(
        body.get("status").and_then(|v| v.as_str()),
        Some("no_app"),
        "static route registration must not shadow /health"
    );
    h.shutdown().await.expect("shutdown");
}
