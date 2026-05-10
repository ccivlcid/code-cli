use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use code_cli_core::Engine;
use code_cli_core::query::TurnEvent;
use code_cli_core::session::Session;
use code_cli_tools::{PermissionAnswer, PermissionPayload, PermissionPrompt};
use serde::Deserialize;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::ServerState;

#[derive(Deserialize)]
pub(crate) struct SessionMessageRequest {
    #[serde(alias = "message")]
    content: String,
}

pub(crate) async fn stream_session_message(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<String>,
    Json(req): Json<SessionMessageRequest>,
) -> impl IntoResponse {
    if !Session::is_valid_id(&id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid session ID" })),
        )
            .into_response();
    }

    let engine = state.get_engine(&id).await;
    let (mut rx, mut perm_rx) = engine.submit(&req.content);
    let stream = async_stream::stream! {
        loop {
            tokio::select! {
                Some(prompt) = perm_rx.recv() => {
                    let event = permission_prompt_sse_event("rest-denied", &prompt);
                    let _ = prompt.response_tx.send(PermissionAnswer::Deny);
                    yield Ok::<Event, Infallible>(event);
                }
                Some(event) = rx.recv() => {
                    let is_done = matches!(event, TurnEvent::TurnComplete { .. });
                    if let Some(event) = turn_event_to_sse(event, &engine).await {
                        yield Ok::<Event, Infallible>(event);
                    }
                    if is_done {
                        break;
                    }
                }
                else => {
                    yield Ok::<Event, Infallible>(
                        json_sse_event("done", serde_json::json!({ "type": "done" }))
                    );
                    break;
                }
            }
        }
    };

    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

pub(crate) fn deny_permission_prompts(mut perm_rx: mpsc::UnboundedReceiver<PermissionPrompt>) {
    tokio::spawn(async move {
        while let Some(prompt) = perm_rx.recv().await {
            let _ = prompt.response_tx.send(PermissionAnswer::Deny);
        }
    });
}

async fn turn_event_to_sse(event: TurnEvent, engine: &Arc<Engine>) -> Option<Event> {
    match event {
        TurnEvent::TextDelta(text) => Some(json_sse_event(
            "text_delta",
            serde_json::json!({ "type": "text_delta", "text": text }),
        )),
        TurnEvent::ThinkingDelta(text) => Some(json_sse_event(
            "thinking_delta",
            serde_json::json!({ "type": "thinking_delta", "text": text }),
        )),
        TurnEvent::ToolStart { id, name, input } => Some(json_sse_event(
            "tool_start",
            serde_json::json!({
                "type": "tool_start",
                "id": id,
                "tool": name,
                "input": input,
            }),
        )),
        TurnEvent::ToolResult {
            tool_use_id,
            name,
            summary,
            content,
            is_error,
        } => Some(json_sse_event(
            "tool_result",
            serde_json::json!({
                "type": "tool_result",
                "tool_use_id": tool_use_id,
                "tool": name,
                "summary": summary,
                "output": content,
                "is_error": is_error,
            }),
        )),
        TurnEvent::ToolProgress(message) => Some(json_sse_event(
            "tool_progress",
            serde_json::json!({ "type": "tool_progress", "message": message }),
        )),
        TurnEvent::UsageUpdated(usage) => Some(json_sse_event(
            "usage",
            serde_json::json!({ "type": "usage", "usage": usage }),
        )),
        TurnEvent::TurnComplete { usage, metrics } => Some(json_sse_event(
            "done",
            serde_json::json!({ "type": "done", "usage": usage, "metrics": metrics }),
        )),
        TurnEvent::RateLimits(rate_limits) => Some(json_sse_event(
            "rate_limits",
            serde_json::json!({ "type": "rate_limits", "rate_limits": rate_limits }),
        )),
        TurnEvent::VerifyOutcome {
            command,
            iteration,
            max_iterations,
            outcome,
        } => Some(json_sse_event(
            "verify_outcome",
            serde_json::json!({
                "type": "verify_outcome",
                "command": command,
                "iteration": iteration,
                "max_iterations": max_iterations,
                "outcome": outcome,
            }),
        )),
        TurnEvent::WorktreeChanged { paths } => Some(json_sse_event(
            "worktree_changed",
            serde_json::json!({
                "type": "worktree_changed",
                "paths": paths,
            }),
        )),
        TurnEvent::ToolContextUpdated(tool_ctx) => {
            *engine.tool_ctx.write().await = tool_ctx;
            None
        }
        TurnEvent::Error(message) => Some(json_sse_event(
            "error",
            serde_json::json!({ "type": "error", "message": message }),
        )),
    }
}

fn permission_prompt_sse_event(id: &str, prompt: &PermissionPrompt) -> Event {
    json_sse_event("permission_required", permission_prompt_json(id, prompt))
}

fn permission_prompt_json(id: &str, prompt: &PermissionPrompt) -> serde_json::Value {
    serde_json::json!({
        "type": "permission_required",
        "id": id,
        "tool_use_id": id,
        "tool": prompt.tool_name,
        "description": prompt.description,
        "input_summary": prompt.input_summary,
        "payload": permission_payload_json(&prompt.payload),
    })
}

pub(crate) fn permission_payload_json(payload: &PermissionPayload) -> serde_json::Value {
    match payload {
        PermissionPayload::None => serde_json::Value::Null,
        PermissionPayload::EditDiff {
            file_path,
            old,
            new,
        } => serde_json::json!({
            "type": "edit_diff",
            "file_path": file_path,
            "old": old,
            "new": new,
        }),
        PermissionPayload::WriteFile {
            file_path,
            contents,
            previous_contents,
            is_overwrite,
        } => serde_json::json!({
            "type": "write_file",
            "file_path": file_path,
            "contents": contents,
            "previous_contents": previous_contents,
            "is_overwrite": is_overwrite,
        }),
    }
}

fn json_sse_event(event: &'static str, value: serde_json::Value) -> Event {
    Event::default().event(event).data(value.to_string())
}
