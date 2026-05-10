//! Non-interactive `--print` runtime: turn-event streaming, ACP NDJSON
//! framing, and stdin prompt fallback. Shared with the in-process ACP
//! handler in `acp.rs` for the dashboard chat path.

use anyhow::Result;
use std::sync::Arc;

use code_cli_core::agent_tool::AgentRuntime;
use code_cli_core::query::TurnEvent;
use code_cli_core::{AppConfig, Engine};
use code_cli_index::GraphHandle;
use code_cli_tools::ToolRegistry;

use crate::cli::HeadlessSessionPolicy;
use crate::runtime::build_content_with_images;

/// Run non-interactive print mode.
///
/// `output_format` selects the stdout shape:
/// - `"text"` (default) — human-readable plain text + stderr metrics.
/// - `"stream-json"` — NDJSON in Claude Code's stream-json format. Used by
///   the pen-pwa dashboard ACP proxy, which spawns
///   `code-cli --print --output-format stream-json -p "<prompt>"` and
///   consumes events line by line. The ACP proxy's parser only inspects
///   `{type:"assistant", message:{content:[{type:"text", text:"..."}]}}`
///   text frames plus the trailing `result` frame for usage totals, so we
///   keep tool events compact (`tool_use` / `tool_result` blocks) without
///   trying to mirror every field Claude emits.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_print_mode(
    prompt: Option<String>,
    images: Vec<std::path::PathBuf>,
    provider: Arc<dyn code_cli_provider::LlmProvider>,
    registry: Arc<ToolRegistry>,
    config: &AppConfig,
    agent_runtime: AgentRuntime,
    graph_handle: Arc<GraphHandle>,
    auto_approve: bool,
    output_format: &str,
    provider_name: &str,
    session_policy: HeadlessSessionPolicy,
) -> Result<()> {
    // Resolve the effective prompt: use -p if it carried a non-empty value,
    // otherwise drain stdin. The ACP proxy (`code-cli-pen-server::acp`) pipes
    // its first WS message to our stdin when spawning code-cli in
    // stream-json mode, so this read is the load-bearing path for the
    // dashboard chat.
    let prompt = match prompt.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => read_prompt_from_stdin()?,
    };
    if prompt.is_empty() {
        eprintln!("Error: --print requires a prompt (via -p or stdin)");
        std::process::exit(1);
    }

    let cwd = std::env::current_dir()?;
    let mut engine = Engine::new_with_agent_runtime(provider, registry, config, cwd, agent_runtime);
    {
        let mut ctx = engine.tool_ctx.write().await;
        ctx.permission_mode = if auto_approve {
            code_cli_tools::PermissionMode::Bypass
        } else {
            code_cli_tools::PermissionMode::Plan
        };
    }
    engine.attach_graph(graph_handle);

    if let HeadlessSessionPolicy::Resume { id } = &session_policy {
        let session = code_cli_core::Session::resume(id)?;
        let report = engine.load_session(&session).await;
        if let Some((current, saved)) = report.provider_mismatch {
            eprintln!(
                "[Session: resumed {id}; saved provider '{saved}' differs from current '{current}']"
            );
        } else {
            eprintln!("[Session: resumed {id}]");
        }
    }

    let (rx, _perm_rx) = if images.is_empty() {
        engine.submit(&prompt)
    } else {
        let blocks = build_content_with_images(&prompt, &images)?;
        engine.submit_with_content(blocks)
    };

    let stream_session_id = engine.tool_ctx.read().await.session_id.clone();
    let completed = match output_format {
        "stream-json" => emit_stream_json(rx, stream_session_id).await?,
        _ => emit_text(rx).await?,
    };

    if completed && session_policy.should_persist() {
        let ctx = engine.tool_ctx.read().await;
        let session_id = ctx.session_id.clone();
        let cwd = ctx.cwd.display().to_string();
        drop(ctx);
        engine
            .save_session(provider_name, engine.current_model(), &cwd, &[], 0)
            .await?;
        eprintln!("[Session: saved {session_id}]");
    }

    Ok(())
}

/// Read prompt text from stdin until EOF. Returns the trimmed payload.
fn read_prompt_from_stdin() -> Result<String> {
    use std::io::Read;
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf)?;
    Ok(buf.trim().to_string())
}

async fn emit_text(mut rx: tokio::sync::mpsc::UnboundedReceiver<TurnEvent>) -> Result<bool> {
    let mut completed = false;
    while let Some(event) = rx.recv().await {
        match event {
            TurnEvent::TextDelta(text) => print!("{}", text),
            TurnEvent::ToolStart { name, .. } => {
                eprintln!("[Tool: {}]", name);
            }
            TurnEvent::ToolResult {
                name,
                summary,
                is_error,
                ..
            } => {
                if is_error {
                    eprintln!("[{}: ERROR] {}", name, summary);
                }
            }
            TurnEvent::TurnComplete { usage, metrics } => {
                completed = true;
                eprintln!(
                    "\n[Tokens: {} in / {} out | total: {}ms | first: {} | speed: {}]",
                    usage.input_tokens,
                    usage.output_tokens,
                    metrics.total_ms,
                    metrics
                        .first_response_ms
                        .map(|ms| format!("{ms}ms"))
                        .unwrap_or_else(|| "n/a".to_string()),
                    metrics
                        .output_tokens_per_second
                        .map(|rate| format!("{rate:.1} tok/s"))
                        .unwrap_or_else(|| "n/a".to_string())
                );
                break;
            }
            TurnEvent::Error(msg) => {
                eprintln!("[Error] {}", msg);
                break;
            }
            _ => {}
        }
    }
    println!();
    Ok(completed)
}

/// NDJSON emitter for `--output-format stream-json`. One JSON object per
/// line, flushed after each write so consumers (pen-pwa's ACP proxy)
/// can read incrementally without buffering games.
async fn emit_stream_json(
    mut rx: tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
    session_id: String,
) -> Result<bool> {
    use std::io::Write;

    let mut accumulated = String::new();
    let mut completed = false;

    write_ndjson_line(&format_acp_init(&session_id))?;
    while let Some(event) = rx.recv().await {
        if matches!(event, TurnEvent::TurnComplete { .. }) {
            completed = true;
        }
        let terminal = matches!(event, TurnEvent::TurnComplete { .. } | TurnEvent::Error(_));
        if let Some(line) = format_acp_event(&event, &session_id, &mut accumulated) {
            write_ndjson_line(&line)?;
        }
        if terminal {
            break;
        }
    }
    let _ = std::io::stdout().flush();
    Ok(completed)
}

/// Build the `system/init` NDJSON line that opens every Claude
/// Code-style stream-json session. ACP consumers (the pen-pwa
/// dashboard included) record `session_id` here.
pub(crate) fn format_acp_init(session_id: &str) -> String {
    serde_json::json!({
        "type": "system",
        "subtype": "init",
        "session_id": session_id,
        "cwd": std::env::current_dir().ok().map(|p| p.display().to_string()),
    })
    .to_string()
}

/// Translate a single [`TurnEvent`] into a Claude Code-compatible NDJSON
/// line. Returns `None` when the event has no on-wire representation
/// (e.g. internal usage updates).
///
/// `accumulated` collects assistant text deltas so the closing `result`
/// frame can carry the full assistant message — matches how upstream
/// surfaces stream-json's terminal frame.
pub(crate) fn format_acp_event(
    event: &TurnEvent,
    session_id: &str,
    accumulated: &mut String,
) -> Option<String> {
    use serde_json::json;
    let value = match event {
        TurnEvent::TextDelta(text) => {
            accumulated.push_str(text);
            json!({
                "type": "assistant",
                "session_id": session_id,
                "message": {
                    "role": "assistant",
                    "content": [{ "type": "text", "text": text }],
                },
            })
        }
        TurnEvent::ToolStart {
            id, name, input, ..
        } => json!({
            "type": "assistant",
            "session_id": session_id,
            "message": {
                "role": "assistant",
                "content": [{
                    "type": "tool_use",
                    "id": id,
                    "name": name,
                    "input": input,
                }],
            },
        }),
        TurnEvent::ToolResult {
            tool_use_id,
            summary,
            is_error,
            ..
        } => json!({
            "type": "user",
            "session_id": session_id,
            "message": {
                "role": "user",
                "content": [{
                    "type": "tool_result",
                    "tool_use_id": tool_use_id,
                    "content": summary,
                    "is_error": is_error,
                }],
            },
        }),
        TurnEvent::TurnComplete { usage, metrics } => json!({
            "type": "result",
            "subtype": "success",
            "session_id": session_id,
            "is_error": false,
            "result": accumulated.clone(),
            "duration_ms": metrics.total_ms,
            "num_turns": 1,
            "usage": {
                "input_tokens": usage.input_tokens,
                "output_tokens": usage.output_tokens,
            },
        }),
        TurnEvent::Error(msg) => json!({
            "type": "result",
            "subtype": "error",
            "session_id": session_id,
            "is_error": true,
            "result": msg,
        }),
        _ => return None,
    };
    Some(value.to_string())
}

fn write_ndjson_line(line: &str) -> Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    out.write_all(line.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}
