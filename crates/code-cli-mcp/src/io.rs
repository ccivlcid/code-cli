use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{ChildStderr, ChildStdout};
use tokio::sync::Mutex;

use crate::client::{McpClient, ReplySlot};
use crate::types::*;

pub(super) async fn reader_loop(
    stdout: ChildStdout,
    pending: Arc<Mutex<HashMap<u64, ReplySlot>>>,
    client: std::sync::Weak<McpClient>,
    dead: Arc<AtomicBool>,
    name: String,
) {
    let mut lines = BufReader::new(stdout).lines();
    loop {
        match lines.next_line().await {
            Ok(Some(line)) if line.trim().is_empty() => continue,
            Ok(Some(line)) => handle_incoming(&line, &pending, &client, &name).await,
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(server = %name, "stdout read error: {}", e);
                break;
            }
        }
    }
    let already_dead = dead.swap(true, Ordering::Relaxed);
    McpClient::drain_pending(&pending, connection_closed_error(&name)).await;
    if !already_dead {
        schedule_auto_restart(client, name);
    }
}

fn schedule_auto_restart(client: std::sync::Weak<McpClient>, name: String) {
    let Some(client) = client.upgrade() else {
        return;
    };
    if !client.spec.auto_restart {
        return;
    }
    tokio::spawn(async move {
        tracing::warn!(server = %name, "MCP server stopped - attempting auto-restart");
        if let Err(e) = client.respawn().await {
            tracing::warn!(server = %name, "MCP auto-restart failed: {}", e);
        }
    });
}

async fn handle_incoming(
    line: &str,
    pending: &Arc<Mutex<HashMap<u64, ReplySlot>>>,
    client: &std::sync::Weak<McpClient>,
    server_name: &str,
) {
    let Ok(msg) = serde_json::from_str::<JsonRpcMessage>(line) else {
        tracing::warn!(
            server = %server_name,
            "ignoring malformed JSON-RPC line: {}",
            truncate(line, 200)
        );
        return;
    };

    if msg.is_response() {
        handle_response(msg, pending, server_name).await;
    } else if msg.is_notification() {
        spawn_notification_handler(msg, client);
    } else {
        tracing::warn!(
            server = %server_name,
            "ignoring JSON-RPC message that is neither response nor notification"
        );
    }
}

async fn handle_response(
    msg: JsonRpcMessage,
    pending: &Arc<Mutex<HashMap<u64, ReplySlot>>>,
    server_name: &str,
) {
    let Some(id) = msg.id else {
        tracing::warn!(server = %server_name, "ignoring malformed JSON-RPC response without id");
        return;
    };
    let outcome = msg.error.map_or_else(
        || Ok(msg.result.unwrap_or(Value::Null)),
        std::result::Result::Err,
    );
    if let Some(tx) = pending.lock().await.remove(&id) {
        let _ = tx.send(outcome);
    } else {
        tracing::debug!(
            server = %server_name,
            id,
            "received response for unknown request - caller likely timed out"
        );
    }
}

fn spawn_notification_handler(msg: JsonRpcMessage, client: &std::sync::Weak<McpClient>) {
    let method = msg.method.unwrap_or_default();
    let params = msg.params.unwrap_or(Value::Null);
    if let Some(client) = client.upgrade() {
        tokio::spawn(async move {
            handle_notification(&client, method, params).await;
        });
    }
}

async fn handle_notification(client: &Arc<McpClient>, method: String, params: Value) {
    match method.as_str() {
        "notifications/tools/list_changed" => refresh_changed_tools(client).await,
        "notifications/message" | "notifications/log" => {
            tracing::info!(server = %client.name(), payload = %params, "{}", method);
        }
        "notifications/progress" => {
            tracing::debug!(server = %client.name(), payload = %params, "progress");
        }
        other => {
            tracing::trace!(
                server = %client.name(),
                payload = %params,
                "unhandled notification {}",
                other
            );
        }
    }
}

async fn refresh_changed_tools(client: &Arc<McpClient>) {
    tracing::debug!(server = %client.name(), "tools list_changed received");
    if let Err(e) = client.refresh_tools().await {
        tracing::warn!(
            server = %client.name(),
            "failed to refresh tools after list_changed: {}",
            e
        );
    }
}

pub(super) async fn stderr_loop(stderr: ChildStderr, name: String) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if !line.trim().is_empty() {
            tracing::warn!(server = %name, "stderr: {}", line);
        }
    }
}

pub(super) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut t: String = s.chars().take(max).collect();
    t.push_str("...");
    t
}

fn connection_closed_error(name: &str) -> JsonRpcError {
    JsonRpcError {
        code: -32099,
        message: format!("MCP server '{name}' connection closed"),
        data: None,
    }
}
