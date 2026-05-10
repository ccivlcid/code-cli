//! Integration tests for `code-cli-mcp` against a real OS subprocess.
//!
//! These tests spawn the `fake_mcp_server` binary that ships with this
//! crate (under `src/bin/`) and exercise the full lifecycle: handshake,
//! tools/list, tools/call (success + isError), unknown tool, request
//! timeout, push notification → auto-refresh, graceful shutdown, dead
//! detection, auto-restart, and protocol-version mismatch.
//!
//! Cargo automatically sets `CARGO_BIN_EXE_<name>` to the absolute path of
//! the produced binary at integration-test build time, so the tests stay
//! portable across Windows/macOS/Linux without any path massaging.

use std::time::Duration;

use code_cli_mcp::{McpClient, McpContent, McpError, McpServerSpec};
use serde_json::json;

/// Build a default spec pointing at the fake server binary, no extra env.
fn fake_spec() -> McpServerSpec {
    let bin = env!("CARGO_BIN_EXE_fake_mcp_server");
    McpServerSpec::new(bin)
}

/// Same but with a single env var (k, v) injected.
fn fake_spec_env(env: &[(&str, &str)]) -> McpServerSpec {
    let mut spec = fake_spec();
    for (k, v) in env {
        spec.env.insert((*k).to_string(), (*v).to_string());
    }
    spec
}

#[tokio::test]
async fn handshake_populates_server_info_and_capabilities() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    let info = client.server_info().await.expect("server_info populated");
    assert_eq!(info.name, "fake_mcp_server");
    assert_eq!(info.version, "0.0.1");

    let caps = client.capabilities().await;
    let tools_cap = caps.tools.expect("tools capability advertised");
    assert!(tools_cap.list_changed);

    client.shutdown().await;
}

#[tokio::test]
async fn tools_list_loads_advertised_catalog() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    let tools = client.tools().await;
    assert_eq!(tools.len(), 2);
    let echo = tools.iter().find(|t| t.name == "echo").unwrap();
    assert!(echo.description.is_some());
    let ann = echo.annotations.as_ref().expect("echo has annotations");
    assert!(ann.is_read_only());
    assert!(ann.is_concurrency_safe());

    client.shutdown().await;
}

#[tokio::test]
async fn call_tool_returns_text_for_success() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    let result = client.call_tool("echo", json!({"x": 1})).await.unwrap();
    assert!(!result.is_error);
    let text: String = result
        .content
        .iter()
        .filter_map(McpContent::as_display_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("echo:"));
    client.shutdown().await;
}

#[tokio::test]
#[allow(non_snake_case)]
async fn call_tool_propagates_isError_camelcase() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    let result = client.call_tool("fail", json!({})).await.unwrap();
    assert!(
        result.is_error,
        "wire field `isError: true` must roundtrip to `is_error == true`"
    );
    client.shutdown().await;
}

#[tokio::test]
async fn unknown_tool_returns_method_not_found_server_error() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    match client.call_tool("nonexistent", json!({})).await {
        Err(McpError::Server { code, message, .. }) => {
            assert_eq!(code, -32601);
            assert!(message.to_lowercase().contains("unknown"));
        }
        other => panic!("expected -32601 server error, got: {:?}", other),
    }
    client.shutdown().await;
}

#[tokio::test]
async fn request_timeout_when_server_is_slow() {
    // 5 s reply delay, but spec has only a 500 ms timeout. The very first
    // turn of the handshake (`initialize`) should hit the timeout and the
    // connect call must surface it as McpError::Timeout.
    let mut spec = fake_spec_env(&[("FAKE_MCP_INIT_DELAY_MS", "5000")]);
    spec.request_timeout = Duration::from_millis(500);

    match McpClient::connect("test", &spec).await {
        Err(McpError::Timeout {
            server,
            timeout_secs,
        }) => {
            assert_eq!(server, "test");
            assert_eq!(timeout_secs, 0); // 500ms rounds down to 0
        }
        Err(other) => panic!("expected Timeout, got {:?}", other),
        Ok(_) => panic!("expected Timeout, but connect succeeded"),
    }
}

#[tokio::test]
async fn list_changed_notification_triggers_refresh() {
    let client = McpClient::connect(
        "test",
        &fake_spec_env(&[("FAKE_MCP_PUSH_LIST_CHANGED", "1")]),
    )
    .await
    .unwrap();

    // Allow the reader task time to receive the push and run refresh_tools.
    tokio::time::sleep(Duration::from_millis(200)).await;

    // The server returns the same list, so we just verify it's still 2 tools
    // and no panic happened in the notification dispatch.
    let tools = client.tools().await;
    assert_eq!(tools.len(), 2);
    client.shutdown().await;
}

#[tokio::test]
async fn shutdown_is_idempotent_and_blocks_further_calls() {
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    client.shutdown().await;
    client.shutdown().await; // second call must be a no-op
    assert!(client.is_dead());

    let err = client.call_tool("echo", json!({})).await.unwrap_err();
    assert!(matches!(err, McpError::NotRunning(_)));
}

#[tokio::test]
async fn protocol_version_mismatch_is_warned_not_fatal() {
    // The fake server replies with `2099-01-01` for the protocolVersion
    // when this env var is set. Connect must still succeed; the warning is
    // an internal `tracing` event we don't capture here.
    let client = McpClient::connect("test", &fake_spec_env(&[("FAKE_MCP_BAD_PROTOCOL", "1")]))
        .await
        .unwrap();
    let info = client.server_info().await.unwrap();
    assert_eq!(info.name, "fake_mcp_server");
    client.shutdown().await;
}

#[tokio::test]
async fn auto_restart_recovers_after_server_crash() {
    let mut spec = fake_spec();
    spec.auto_restart = true;

    let client = McpClient::connect("test", &spec).await.unwrap();
    // Force the server to die by closing stdin via shutdown.
    client.shutdown().await;
    assert!(client.is_dead());

    // call_tool with auto_restart=true must respawn the server and succeed.
    let result = client.call_tool("echo", json!({"after": "respawn"})).await;
    assert!(
        result.is_ok(),
        "auto_restart should have respawned the server: {:?}",
        result.err()
    );
    let result = result.unwrap();
    assert!(!result.is_error);
    let text: String = result
        .content
        .iter()
        .filter_map(McpContent::as_display_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("respawn"));

    client.shutdown().await;
}

#[tokio::test]
async fn auto_restart_disabled_keeps_dead_state() {
    // Without auto_restart, a dead server should NOT be respawned. The call
    // must surface a NotRunning/ConnectionLost error.
    let client = McpClient::connect("test", &fake_spec()).await.unwrap();
    client.shutdown().await;
    assert!(client.is_dead());

    let err = client.call_tool("echo", json!({})).await.unwrap_err();
    assert!(
        matches!(
            err,
            McpError::NotRunning(_) | McpError::ConnectionLost { .. }
        ),
        "expected NotRunning/ConnectionLost, got {:?}",
        err
    );
}
