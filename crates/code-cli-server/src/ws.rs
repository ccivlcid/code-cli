use axum::{
    extract::{
        Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::IntoResponse,
};
use code_cli_core::Engine;
use code_cli_core::query::{ResponseMetrics, TurnEvent};
use code_cli_provider::TokenUsage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

use crate::ServerState;
use code_cli_core::session::Session;
use code_cli_tools::{PermissionAnswer, PermissionPrompt};

/// WebSocket handler.
pub(crate) async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<ServerState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

/// Session-scoped WebSocket handler matching the documented API path.
pub(crate) async fn session_ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<ServerState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if !Session::is_valid_id(&id) {
        return (StatusCode::BAD_REQUEST, "Invalid session ID").into_response();
    }
    let engine = state.get_engine(&id).await;
    ws.on_upgrade(move |socket| run_ws_loop(socket, engine))
        .into_response()
}

async fn handle_ws(socket: WebSocket, state: Arc<ServerState>) {
    run_ws_loop(socket, create_ws_engine(&state)).await;
}

fn create_ws_engine(state: &Arc<ServerState>) -> Arc<Engine> {
    Arc::new(Engine::new_with_agent_runtime(
        state.provider.clone(),
        state.registry.clone(),
        &state.config,
        std::path::PathBuf::from(&state.cwd),
        state.agent_runtime.clone(),
    ))
}

async fn run_ws_loop(mut socket: WebSocket, engine: Arc<Engine>) {
    // Backpressure: 1024 events. If the consumer (this loop's recv) lags more
    // than 1024 events behind the producer (spawn_ws_turn), .send().await
    // blocks the producer — exposing slowness as latency rather than memory
    // growth.
    let (event_tx, mut event_rx) = mpsc::channel::<WsLoopEvent>(1024);
    let mut turn_active = false;
    let mut next_turn_id = 0u64;
    let mut pending_permissions = HashMap::new();

    loop {
        tokio::select! {
            Some(loop_event) = event_rx.recv() => {
                if !handle_ws_loop_event(
                    &mut socket,
                    &engine,
                    next_turn_id,
                    &mut turn_active,
                    &mut pending_permissions,
                    loop_event,
                )
                .await
                {
                    return;
                }
            }
            maybe_msg = socket.recv() => {
                if !handle_ws_socket_message(
                    &mut socket,
                    &engine,
                    &event_tx,
                    &mut turn_active,
                    &mut next_turn_id,
                    &mut pending_permissions,
                    maybe_msg,
                )
                .await
                {
                    return;
                }
            }
        }
    }
}

async fn handle_ws_socket_message(
    socket: &mut WebSocket,
    engine: &Arc<Engine>,
    event_tx: &mpsc::Sender<WsLoopEvent>,
    turn_active: &mut bool,
    next_turn_id: &mut u64,
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
    maybe_msg: Option<Result<Message, axum::Error>>,
) -> bool {
    let Some(Ok(msg)) = maybe_msg else {
        engine.cancel();
        return false;
    };
    let Message::Text(text) = msg else {
        return true;
    };
    handle_ws_request(
        socket,
        engine,
        event_tx,
        turn_active,
        next_turn_id,
        pending_permissions,
        &text,
    )
    .await
}

async fn handle_ws_loop_event(
    socket: &mut WebSocket,
    engine: &Arc<Engine>,
    next_turn_id: u64,
    turn_active: &mut bool,
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
    loop_event: WsLoopEvent,
) -> bool {
    match loop_event {
        WsLoopEvent::Turn(turn_event) => {
            handle_ws_turn_event(socket, engine, next_turn_id, turn_active, turn_event).await
        }
        WsLoopEvent::Permission(prompt) => {
            handle_ws_permission_prompt(socket, next_turn_id, pending_permissions, prompt).await
        }
    }
}

async fn handle_ws_turn_event(
    socket: &mut WebSocket,
    engine: &Arc<Engine>,
    next_turn_id: u64,
    turn_active: &mut bool,
    turn_event: WsTurnEvent,
) -> bool {
    if turn_event.turn_id + 1 != next_turn_id {
        return true;
    }
    let is_done = matches!(turn_event.event, WsEvent::Done { .. });
    if send_ws_event(socket, &turn_event.event).await.is_err() {
        engine.cancel();
        return false;
    }
    if is_done {
        *turn_active = false;
    }
    true
}

async fn handle_ws_permission_prompt(
    socket: &mut WebSocket,
    next_turn_id: u64,
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
    prompt: WsPermissionPrompt,
) -> bool {
    if prompt.turn_id + 1 != next_turn_id {
        let _ = prompt.prompt.response_tx.send(PermissionAnswer::Deny);
        return true;
    }

    let payload = crate::sse::permission_payload_json(&prompt.prompt.payload);
    let event = WsEvent::PermissionRequired {
        id: prompt.id.clone(),
        tool_use_id: prompt.id.clone(),
        tool: prompt.prompt.tool_name.clone(),
        description: prompt.prompt.description.clone(),
        input_summary: prompt.prompt.input_summary.clone(),
        payload,
    };
    let response_tx = prompt.prompt.response_tx;
    pending_permissions.insert(prompt.id, response_tx);
    send_ws_event(socket, &event).await.is_ok()
}

async fn handle_ws_request(
    socket: &mut WebSocket,
    engine: &Arc<Engine>,
    event_tx: &mpsc::Sender<WsLoopEvent>,
    turn_active: &mut bool,
    next_turn_id: &mut u64,
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
    text: &str,
) -> bool {
    match serde_json::from_str::<WsRequest>(text) {
        Ok(WsRequest::Submit { content }) => {
            submit_ws_turn(socket, engine, event_tx, turn_active, next_turn_id, content).await
        }
        Ok(WsRequest::Cancel) => {
            engine.cancel();
            deny_pending_permissions(pending_permissions);
            true
        }
        Ok(WsRequest::PermissionResponse {
            tool_use_id,
            id,
            answer,
        }) => {
            let permission_id = tool_use_id.or(id).unwrap_or_default();
            answer_ws_permission(socket, pending_permissions, permission_id, answer).await
        }
        Err(e) => {
            let event = WsEvent::Error {
                message: format!("Invalid request: {}", e),
            };
            send_ws_event(socket, &event).await.is_ok()
        }
    }
}

async fn answer_ws_permission(
    socket: &mut WebSocket,
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
    permission_id: String,
    answer: String,
) -> bool {
    if permission_id.is_empty() {
        let event = WsEvent::Error {
            message: "permission_response requires tool_use_id or id".to_string(),
        };
        return send_ws_event(socket, &event).await.is_ok();
    }

    let Some(answer) = parse_permission_answer(&answer) else {
        let event = WsEvent::Error {
            message: "permission_response answer must be allow, always_allow, or deny".to_string(),
        };
        return send_ws_event(socket, &event).await.is_ok();
    };

    let Some(response_tx) = pending_permissions.remove(&permission_id) else {
        let event = WsEvent::Error {
            message: format!("Unknown permission request: {permission_id}"),
        };
        return send_ws_event(socket, &event).await.is_ok();
    };

    let _ = response_tx.send(answer);
    true
}

fn parse_permission_answer(answer: &str) -> Option<PermissionAnswer> {
    match answer {
        "allow" => Some(PermissionAnswer::Allow),
        "always_allow" => Some(PermissionAnswer::AlwaysAllow),
        "deny" => Some(PermissionAnswer::Deny),
        _ => None,
    }
}

fn deny_pending_permissions(
    pending_permissions: &mut HashMap<String, oneshot::Sender<PermissionAnswer>>,
) {
    for (_, response_tx) in pending_permissions.drain() {
        let _ = response_tx.send(PermissionAnswer::Deny);
    }
}

async fn submit_ws_turn(
    socket: &mut WebSocket,
    engine: &Arc<Engine>,
    event_tx: &mpsc::Sender<WsLoopEvent>,
    turn_active: &mut bool,
    next_turn_id: &mut u64,
    content: String,
) -> bool {
    if *turn_active {
        let event = WsEvent::Error {
            message: "A turn is already running. Cancel it before submitting another message."
                .to_string(),
        };
        return send_ws_event(socket, &event).await.is_ok();
    }
    let turn_id = *next_turn_id;
    *next_turn_id = next_turn_id.saturating_add(1);
    *turn_active = true;
    spawn_ws_turn(engine.clone(), event_tx.clone(), turn_id, content).await;
    true
}

async fn spawn_ws_turn(
    engine: Arc<Engine>,
    event_tx: mpsc::Sender<WsLoopEvent>,
    turn_id: u64,
    content: String,
) {
    let (mut rx, mut perm_rx) = engine.submit(&content);

    tokio::spawn(async move {
        let mut next_permission = 0u64;
        loop {
            tokio::select! {
                Some(prompt) = perm_rx.recv() => {
                    let permission_id = format!("perm-{turn_id}-{next_permission}");
                    next_permission = next_permission.saturating_add(1);
                    if event_tx
                        .send(WsLoopEvent::Permission(WsPermissionPrompt {
                            turn_id,
                            id: permission_id,
                            prompt,
                        }))
                        .await
                        .is_err()
                    {
                        engine.cancel();
                        return;
                    }
                }
                Some(event) = rx.recv() => {
                    let is_done = matches!(event, TurnEvent::TurnComplete { .. });
                    if let Some(ws_event) = turn_event_to_ws(event, &engine).await
                        && event_tx
                            .send(WsLoopEvent::Turn(WsTurnEvent {
                                turn_id,
                                event: ws_event,
                            }))
                            .await
                            .is_err()
                    {
                        engine.cancel();
                        return;
                    }
                    if is_done {
                        return;
                    }
                }
                else => {
                    let _ = event_tx
                        .send(WsLoopEvent::Turn(WsTurnEvent {
                            turn_id,
                            event: WsEvent::Done {
                                usage: TokenUsage::default(),
                                metrics: ResponseMetrics::default(),
                            },
                        }))
                        .await;
                    return;
                }
            }
        }
    });
}

async fn turn_event_to_ws(event: TurnEvent, engine: &Arc<Engine>) -> Option<WsEvent> {
    match event {
        TurnEvent::TextDelta(text) => Some(WsEvent::TextDelta { text }),
        TurnEvent::ToolStart { name, .. } => Some(WsEvent::ToolStart { tool: name }),
        TurnEvent::ToolResult {
            name,
            summary,
            is_error,
            ..
        } => Some(WsEvent::ToolResult {
            tool: name,
            summary,
            is_error,
        }),
        TurnEvent::ToolProgress(message) => Some(WsEvent::ToolProgress { message }),
        TurnEvent::UsageUpdated(usage) => Some(WsEvent::Usage { usage }),
        TurnEvent::VerifyOutcome {
            command,
            iteration,
            max_iterations,
            outcome,
        } => Some(WsEvent::VerifyOutcome {
            command,
            iteration,
            max_iterations,
            outcome,
        }),
        TurnEvent::WorktreeChanged { paths } => Some(WsEvent::WorktreeChanged { paths }),
        TurnEvent::TurnComplete { usage, metrics } => Some(WsEvent::Done { usage, metrics }),
        TurnEvent::ToolContextUpdated(tool_ctx) => {
            *engine.tool_ctx.write().await = tool_ctx;
            None
        }
        TurnEvent::Error(message) => Some(WsEvent::Error { message }),
        _ => None,
    }
}

async fn send_ws_event(socket: &mut WebSocket, event: &WsEvent) -> Result<(), axum::Error> {
    let Ok(json) = serde_json::to_string(event) else {
        return Ok(());
    };
    socket.send(Message::Text(json.into())).await
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum WsRequest {
    #[serde(rename = "submit")]
    Submit { content: String },
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(rename = "permission_response")]
    PermissionResponse {
        #[serde(default)]
        tool_use_id: Option<String>,
        #[serde(default)]
        id: Option<String>,
        answer: String,
    },
}

enum WsLoopEvent {
    Turn(WsTurnEvent),
    Permission(WsPermissionPrompt),
}

struct WsTurnEvent {
    turn_id: u64,
    event: WsEvent,
}

struct WsPermissionPrompt {
    turn_id: u64,
    id: String,
    prompt: PermissionPrompt,
}

#[derive(Serialize)]
#[serde(tag = "type")]
enum WsEvent {
    #[serde(rename = "text_delta")]
    TextDelta { text: String },
    #[serde(rename = "tool_start")]
    ToolStart { tool: String },
    #[serde(rename = "tool_progress")]
    ToolProgress { message: String },
    #[serde(rename = "tool_result")]
    ToolResult {
        tool: String,
        summary: String,
        is_error: bool,
    },
    #[serde(rename = "usage")]
    Usage { usage: TokenUsage },
    #[serde(rename = "verify_outcome")]
    VerifyOutcome {
        command: String,
        iteration: u32,
        max_iterations: u32,
        outcome: code_cli_core::verify::VerifyOutcome,
    },
    #[serde(rename = "worktree_changed")]
    WorktreeChanged { paths: Vec<String> },
    #[serde(rename = "permission_required")]
    PermissionRequired {
        id: String,
        tool_use_id: String,
        tool: String,
        description: String,
        input_summary: String,
        payload: serde_json::Value,
    },
    #[serde(rename = "done")]
    Done {
        usage: TokenUsage,
        metrics: ResponseMetrics,
    },
    #[serde(rename = "error")]
    Error { message: String },
}

#[cfg(test)]
mod tests;
