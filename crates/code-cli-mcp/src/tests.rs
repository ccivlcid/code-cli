use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, oneshot};

use crate::client::{McpClient, ReplySlot};
use crate::config::McpServerSpec;
use crate::error::McpError;
use crate::io::truncate;
use crate::types::JsonRpcError;

fn echo_spec() -> McpServerSpec {
    McpServerSpec::new("/non/existent/binary")
}

#[test]
fn spec_default_timeout_is_30s() {
    assert_eq!(echo_spec().request_timeout, Duration::from_secs(30));
}

#[test]
fn truncate_keeps_short_strings_intact() {
    assert_eq!(truncate("hello", 10), "hello");
}

#[test]
fn truncate_caps_long_strings_with_ellipsis() {
    let out = truncate(&"x".repeat(50), 10);
    assert_eq!(out.chars().count(), 13);
    assert!(out.ends_with("..."));
}

#[test]
fn mcp_error_display_includes_server_name() {
    let e = McpError::Timeout {
        server: "fs".into(),
        timeout_secs: 30,
    };
    let s = e.to_string();
    assert!(s.contains("fs"));
    assert!(s.contains("30s"));
}

#[test]
fn mcp_error_server_variant_carries_code() {
    let e = McpError::Server {
        server: "x".into(),
        code: -32601,
        message: "Method not found".into(),
        data: None,
    };
    assert!(e.to_string().contains("-32601"));
}

#[tokio::test(flavor = "current_thread")]
async fn drain_pending_fails_all_outstanding_with_reason() {
    let pending: Arc<Mutex<HashMap<u64, ReplySlot>>> = Arc::new(Mutex::new(HashMap::new()));
    let (tx_a, rx_a) = oneshot::channel();
    let (tx_b, rx_b) = oneshot::channel();
    pending.lock().await.insert(1, tx_a);
    pending.lock().await.insert(2, tx_b);

    McpClient::drain_pending(
        &pending,
        JsonRpcError {
            code: -32099,
            message: "shutting down".into(),
            data: None,
        },
    )
    .await;

    assert!(matches!(rx_a.await, Ok(Err(ref e)) if e.code == -32099));
    assert!(matches!(rx_b.await, Ok(Err(ref e)) if e.code == -32099));
    assert!(pending.lock().await.is_empty());
}
