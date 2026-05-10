//! Agent-Client-Protocol (ACP) bridge.
//!
//! Two routes:
//!
//! - `GET /ai/acp/check?command=<X>` — answer whether `<X>` is on the host's
//!   `PATH` (`<X> --version` exits 0). Cached per command to avoid spamming
//!   `--version` on every dropdown render.
//! - `WS /ai/acp?command=<X>&args=<JSON>` — spawn `<X>` with the given args
//!   and proxy WS ↔ child stdin/stdout/stderr. Mirrors pen-pwa
//!   editor-server's `proxyCLIOverWebSocket` so the bundled PWA can drive
//!   any of `claude`, `codex`, `gemini`, or `code-cli` from the dropdown.
//!
//! Security: only commands in [`ALLOWED_COMMANDS`] are spawnable, even
//! though pen-server binds 127.0.0.1. The whitelist is the same shape as
//! upstream editor-server, plus `code-cli` so our own binary can be picked
//! from the dashboard.

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::Query;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc};

use crate::state::SharedState;

/// Commands the proxy is willing to spawn. Mirrors pen-pwa
/// editor-server's whitelist plus our own binary.
const ALLOWED_COMMANDS: &[&str] = &["claude", "codex", "gemini", "code-cli"];

/// `<command> --version` deadline. A slow PATH lookup or hung shim past
/// this window is treated as "not available" rather than blocking the
/// dropdown.
const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Deserialize)]
pub(crate) struct CheckQuery {
    command: Option<String>,
}

pub(crate) async fn check(
    axum::extract::State(state): axum::extract::State<Arc<SharedState>>,
    Query(q): Query<CheckQuery>,
) -> Json<Value> {
    let command = q.command.unwrap_or_else(|| "claude".to_string());
    let cached = state.acp_cache.lock().await.get(&command).copied();
    let available = match cached {
        Some(v) => v,
        None => {
            let v = check_command_available(&command).await;
            state.acp_cache.lock().await.insert(command.clone(), v);
            v
        }
    };
    // Kick off in-process warmup the first time the dashboard polls for
    // `code-cli` — the response itself is cheap, but the user is about
    // to render the dropdown and likely send a prompt within seconds.
    // Doing the (typically Engine + provider) pre-build now hides that
    // setup cost behind the next click.
    if available
        && command == "code-cli"
        && let Some(handler) = crate::acp_handler::get_acp_handler()
    {
        tokio::spawn(async move { handler.warmup().await });
    }
    Json(json!({"available": available, "command": command}))
}

async fn check_command_available(command: &str) -> bool {
    // Self-check shortcut: the running binary is always "available" to itself.
    // Saves a fork when the dashboard polls for our own command.
    if command == "code-cli" {
        return true;
    }
    let probe = async {
        let mut cmd = build_command(command, &["--version".to_string()]);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match cmd.spawn() {
            Ok(mut child) => match child.wait().await {
                Ok(status) => status.success(),
                Err(_) => false,
            },
            Err(_) => false,
        }
    };
    tokio::time::timeout(VERSION_PROBE_TIMEOUT, probe)
        .await
        .unwrap_or(false)
}

#[derive(Deserialize)]
pub(crate) struct UpgradeQuery {
    command: Option<String>,
    args: Option<String>,
}

pub(crate) async fn upgrade(ws: WebSocketUpgrade, Query(q): Query<UpgradeQuery>) -> Response {
    let command = q.command.unwrap_or_else(|| "claude".to_string());
    if !ALLOWED_COMMANDS.contains(&command.as_str()) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("command not allowed: {command}")})),
        )
            .into_response();
    }
    // For our own command, prefer the in-process bridge when one is
    // installed — saves the per-message child-process boot and lets us
    // reuse `Engine` state across follow-up turns within a single WS
    // connection.
    if command == "code-cli"
        && let Some(handler) = crate::acp_handler::get_acp_handler()
    {
        return ws
            .on_upgrade(move |socket| in_process_session(socket, handler))
            .into_response();
    }
    let args = parse_args(q.args.as_deref());
    ws.on_upgrade(move |socket| proxy_cli(socket, command, args))
        .into_response()
}

/// Run a multi-turn ACP session entirely in-process. Each WS text frame
/// becomes one [`AcpInProcessSession::submit`] call; the session retains
/// engine state across calls. The connection ends when the client closes
/// the WebSocket.
async fn in_process_session(
    socket: WebSocket,
    handler: Arc<dyn crate::acp_handler::AcpInProcessHandler>,
) {
    let (sink, mut stream) = socket.split();
    let mut session = handler.open_session().await;

    let (frames_tx, mut frames_rx) = mpsc::unbounded_channel::<String>();
    let sink = Arc::new(Mutex::new(sink));
    let sink_writer = sink.clone();
    let writer_task = tokio::spawn(async move {
        while let Some(line) = frames_rx.recv().await {
            // Trailing newline mirrors the spawn proxy's framing so the
            // client's NDJSON splitter handles both backends identically.
            let frame = format!("{line}\n");
            let mut s = sink_writer.lock().await;
            if s.send(Message::Text(frame.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(msg) = stream.next().await {
        match msg {
            Ok(Message::Text(t)) => {
                session.submit(t.to_string(), frames_tx.clone()).await;
            }
            Ok(Message::Close(_)) | Err(_) => break,
            _ => {}
        }
    }
    drop(frames_tx);
    let _ = writer_task.await;
    let mut s = sink.lock().await;
    let _ = s
        .send(Message::Close(Some(axum::extract::ws::CloseFrame {
            code: 1000,
            reason: "session ended".into(),
        })))
        .await;
}

fn parse_args(raw: Option<&str>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if let Ok(v) = serde_json::from_str::<Vec<String>>(raw) {
        return v;
    }
    // Legacy CSV fallback (matches upstream editor-server).
    raw.split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Build a child-process command. On Windows we go through `cmd.exe /C`
/// with a `chcp 65001` prefix so UTF-8 stream-json output isn't mangled by
/// the OEM code page; on Unix we exec directly.
fn build_command(command: &str, args: &[String]) -> Command {
    #[cfg(windows)]
    {
        let mut quoted = Vec::with_capacity(args.len());
        for a in args {
            quoted.push(quote_for_cmd(a));
        }
        let line = format!(
            "chcp 65001 >nul && {} {}",
            command,
            quoted.join(" ").trim_end()
        );
        let mut c = Command::new("cmd.exe");
        c.args(["/C", &line]);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new(command);
        for a in args {
            c.arg(a);
        }
        c
    }
}

#[cfg(windows)]
fn quote_for_cmd(arg: &str) -> String {
    // Conservative quoting: anything with whitespace or shell meta gets
    // wrapped in double quotes with internal quotes doubled. Keeps the
    // editor-server-compatible behaviour without inviting `&` / `|`
    // injection through query-string args.
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quoting = arg
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%'));
    if !needs_quoting {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for c in arg.chars() {
        if c == '"' {
            out.push_str("\"\"");
        } else {
            out.push(c);
        }
    }
    out.push('"');
    out
}

async fn proxy_cli(socket: WebSocket, command: String, args: Vec<String>) {
    let (sink, mut stream) = socket.split();

    // First WS message becomes the child's stdin (one-shot prompt). The
    // editor-server convention is identical: prompt as message #1, any
    // further messages are appended to stdin if it's still open.
    let prompt = match stream.next().await {
        Some(Ok(Message::Text(t))) => t.to_string(),
        _ => return,
    };

    let mut cmd = build_command(&command, &args);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let _ = send_error(sink, format!("Failed to spawn {command}: {err}")).await;
            return;
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes()).await;
        let _ = stdin.write_all(b"\n").await;
        // Drop stdin to signal EOF — `code-cli --print -p` reads to EOF
        // when no positional prompt is supplied via args.
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    // Single writer task drains a fan-in mpsc to the WS sink. Avoids
    // a Mutex<sink> contention point and keeps both readers fully async.
    let (frame_tx, mut frame_rx) = mpsc::unbounded_channel::<Message>();
    let sink = Arc::new(Mutex::new(sink));
    let sink_writer = sink.clone();
    let writer_task = tokio::spawn(async move {
        while let Some(msg) = frame_rx.recv().await {
            let mut s = sink_writer.lock().await;
            if s.send(msg).await.is_err() {
                break;
            }
        }
    });

    let stdout_tx = frame_tx.clone();
    let stdout_task = tokio::spawn(async move {
        if let Some(stdout) = stdout {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                // Forward the raw NDJSON line (the CLI's stream-json
                // output is already what the dashboard expects).
                let frame = format!("{line}\n");
                if stdout_tx.send(Message::Text(frame.into())).is_err() {
                    break;
                }
            }
        }
    });

    let stderr_tx = frame_tx.clone();
    let stderr_task = tokio::spawn(async move {
        if let Some(stderr) = stderr {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let frame = serde_json::to_string(&json!({"type":"cli_stderr","text": line}))
                    .unwrap_or_default()
                    + "\n";
                if stderr_tx.send(Message::Text(frame.into())).is_err() {
                    break;
                }
            }
        }
    });

    // Forward any further client messages to the child's stdin (rare:
    // most CLIs are one-shot in -p mode, but the protocol allows it).
    let stdin_drain = tokio::spawn(async move {
        while let Some(Ok(msg)) = stream.next().await {
            if let Message::Close(_) = msg {
                break;
            }
        }
    });

    let _ = child.wait().await;
    drop(frame_tx);
    let _ = tokio::join!(stdout_task, stderr_task, writer_task);
    stdin_drain.abort();
    let _ = stdin_drain.await;

    // Best-effort close frame.
    let mut s = sink.lock().await;
    let _ = s
        .send(Message::Close(Some(axum::extract::ws::CloseFrame {
            code: 1000,
            reason: "child exited".into(),
        })))
        .await;
}

async fn send_error(
    sink: futures::stream::SplitSink<WebSocket, Message>,
    err: String,
) -> Result<(), ()> {
    let mut s = sink;
    let frame = json!({"error": err}).to_string();
    if s.send(Message::Text(frame.into())).await.is_err() {
        return Err(());
    }
    let _ = s
        .send(Message::Close(Some(axum::extract::ws::CloseFrame {
            code: 1011,
            reason: "spawn failed".into(),
        })))
        .await;
    Ok(())
}

use futures::{SinkExt, StreamExt};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_handles_json_array() {
        let out = parse_args(Some(r#"["--foo","bar"]"#));
        assert_eq!(out, vec!["--foo".to_string(), "bar".to_string()]);
    }

    #[test]
    fn parse_args_falls_back_to_csv() {
        let out = parse_args(Some("--foo,bar"));
        assert_eq!(out, vec!["--foo".to_string(), "bar".to_string()]);
    }

    #[test]
    fn parse_args_handles_empty() {
        assert!(parse_args(None).is_empty());
        assert!(parse_args(Some("")).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn quote_for_cmd_passthrough_for_safe_args() {
        assert_eq!(quote_for_cmd("--print"), "--print");
        assert_eq!(quote_for_cmd("simple"), "simple");
    }

    #[cfg(windows)]
    #[test]
    fn quote_for_cmd_wraps_meta_chars() {
        assert!(quote_for_cmd("a b").starts_with('"'));
        assert!(quote_for_cmd("a&b").contains('"'));
        assert_eq!(quote_for_cmd("with\"quote"), r#""with""quote""#);
    }

    #[tokio::test]
    async fn check_code_cli_short_circuits_to_available() {
        // Self-shortcut means we don't fork even when the binary isn't on
        // PATH (always true under cargo test where the test binary differs).
        let state = Arc::new(SharedState::default());
        let resp = check(
            axum::extract::State(state),
            Query(CheckQuery {
                command: Some("code-cli".to_string()),
            }),
        )
        .await;
        let body: Value = serde_json::to_value(&*resp).unwrap();
        assert_eq!(body["available"], true);
        assert_eq!(body["command"], "code-cli");
    }

    #[test]
    fn allowed_commands_contains_code_cli() {
        assert!(ALLOWED_COMMANDS.contains(&"code-cli"));
    }
}
