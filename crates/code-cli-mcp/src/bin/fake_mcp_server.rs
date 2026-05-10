//! Test-only MCP server. Speaks JSON-RPC 2.0 over stdio so the integration
//! tests can spawn a real OS subprocess without depending on Node, Python,
//! or any external MCP server.
//!
//! Behavior is configurable via env vars so each test can pick its own
//! scenario without spawning a different binary:
//!
//! - `FAKE_MCP_DELAY_MS` — sleep this many ms before replying to every
//!   `tools/call`. Used to drive timeout tests.
//! - `FAKE_MCP_INIT_DELAY_MS` — sleep before replying to `initialize`.
//!   Drives connect-timeout tests.
//! - `FAKE_MCP_PUSH_LIST_CHANGED` — when set to `1`, push a
//!   `notifications/tools/list_changed` notification right after the
//!   `notifications/initialized` is observed.
//! - `FAKE_MCP_STDERR_LINE` — when set, prints this line to stderr at startup
//!   (used to verify our stderr → tracing pipeline).
//! - `FAKE_MCP_BAD_PROTOCOL` — return a non-2024-11-05 protocol version in
//!   `initialize`'s response (used to verify mismatch warning is non-fatal).
//!
//! The two advertised tools:
//! - `echo` — returns `[text: "echo: <args>"]` with `isError=false`. Tagged
//!   `readOnlyHint=true, idempotentHint=true`.
//! - `fail` — returns `isError=true` with text `"intentional failure"`.
//!
//! Other behaviors:
//! - Unknown method → JSON-RPC error -32601 (Method not found).
//! - Unknown tool name in `tools/call` → -32601.
//! - The server stops gracefully on stdin EOF.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

fn main() {
    if let Ok(line) = std::env::var("FAKE_MCP_STDERR_LINE") {
        eprintln!("{}", line);
    }

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut stdout = stdout.lock();

    let call_delay = parse_duration_ms("FAKE_MCP_DELAY_MS");
    let init_delay = parse_duration_ms("FAKE_MCP_INIT_DELAY_MS");
    let push_list_changed = env_flag("FAKE_MCP_PUSH_LIST_CHANGED");
    let bad_protocol = env_flag("FAKE_MCP_BAD_PROTOCOL");

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };

        // Notifications carry no `id`. Honor `notifications/initialized` by
        // optionally pushing `tools/list_changed`.
        let Some(id) = req.get("id").and_then(|v| v.as_u64()) else {
            if push_list_changed
                && req.get("method").and_then(|m| m.as_str()) == Some("notifications/initialized")
            {
                let push = json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/tools/list_changed",
                    "params": {}
                });
                let _ = writeln!(stdout, "{}", push);
                let _ = stdout.flush();
            }
            continue;
        };

        let method = req
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();

        if method == "initialize" {
            std::thread::sleep(init_delay);
        } else if method == "tools/call" {
            std::thread::sleep(call_delay);
        }

        let response = match method.as_str() {
            "initialize" => {
                let proto = if bad_protocol {
                    "2099-01-01"
                } else {
                    "2024-11-05"
                };
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": proto,
                        "capabilities": { "tools": { "listChanged": true } },
                        "serverInfo": {
                            "name": "fake_mcp_server",
                            "version": "0.0.1"
                        }
                    }
                })
            }
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "tools": [
                        {
                            "name": "echo",
                            "description": "Echoes the provided arguments back as text",
                            "inputSchema": { "type": "object" },
                            "annotations": {
                                "readOnlyHint": true,
                                "idempotentHint": true
                            }
                        },
                        {
                            "name": "fail",
                            "description": "Always replies with isError=true",
                            "inputSchema": { "type": "object" }
                        }
                    ]
                }
            }),
            "tools/call" => tools_call_response(id, req.get("params")),
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32601,
                    "message": format!("method not found: {}", method)
                }
            }),
        };

        let _ = writeln!(stdout, "{}", response);
        let _ = stdout.flush();
    }
}

fn tools_call_response(id: u64, params: Option<&Value>) -> Value {
    let params = params.cloned().unwrap_or_else(|| json!({}));
    let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match name {
        "echo" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [
                    { "type": "text", "text": format!("echo: {}", args) }
                ],
                "isError": false
            }
        }),
        "fail" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [
                    { "type": "text", "text": "intentional failure" }
                ],
                "isError": true
            }
        }),
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("unknown tool: {}", other)
            }
        }),
    }
}

fn parse_duration_ms(var: &str) -> Duration {
    std::env::var(var)
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::ZERO)
}

fn env_flag(var: &str) -> bool {
    std::env::var(var).map(|v| v == "1").unwrap_or(false)
}
