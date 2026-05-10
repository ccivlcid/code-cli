use axum::Json;
use axum::extract::State;
use axum::response::sse::Event;
use axum::response::{IntoResponse, Response, Sse};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use code_cli_core::query::TurnEvent;

use crate::ServerState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCard {
    protocol_version: String,
    name: String,
    description: String,
    url: String,
    version: String,
    default_input_modes: Vec<String>,
    default_output_modes: Vec<String>,
    capabilities: Capabilities,
    skills: Vec<Skill>,
}

#[derive(Serialize)]
pub struct Capabilities {
    streaming: bool,
}

#[derive(Serialize)]
pub struct Skill {
    id: String,
    name: String,
    description: String,
}

pub async fn agent_card() -> impl IntoResponse {
    let card = AgentCard {
        protocol_version: "0.3.0".to_string(),
        name: "code-cli Enterprise Agent".to_string(),
        description: "Analyze repositories, propose safe diffs, run approved tests, and create pull requests.".to_string(),
        url: "https://code-cli-agent.company.com/a2a".to_string(),
        version: "0.1.0".to_string(),
        default_input_modes: vec!["text/plain".to_string()],
        default_output_modes: vec!["text/plain".to_string()],
        capabilities: Capabilities { streaming: true },
        skills: vec![
            Skill {
                id: "code-analysis".to_string(),
                name: "Code analysis".to_string(),
                description: "Analyze repository structure and explain code.".to_string(),
            },
            Skill {
                id: "diff-proposal".to_string(),
                name: "Diff proposal".to_string(),
                description: "Create safe change plans and proposed diffs.".to_string(),
            },
            Skill {
                id: "approved-pr".to_string(),
                name: "Approved PR creation".to_string(),
                description: "Create pull requests after explicit approval.".to_string(),
            },
        ],
    };
    Json(card)
}

#[derive(Deserialize)]
pub struct A2aRequest {
    pub message: String,
    #[serde(default)]
    pub task_id: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum A2aChunk {
    TextDelta { text: String },
    ToolCall { name: String, summary: String },
    ToolResult { name: String, summary: String },
    Done,
    Error { message: String },
}

pub async fn a2a_handler(
    State(state): State<Arc<ServerState>>,
    Json(req): Json<A2aRequest>,
) -> Response {
    let session_id = req
        .task_id
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let engine = state.get_engine(&session_id).await;
    let (mut rx, perm_rx) = engine.submit(&req.message);

    // For now, auto-deny permissions in PoC/streaming mode, or implement nonce logic later.
    crate::sse::deny_permission_prompts(perm_rx);

    let stream = async_stream::stream! {
        while let Some(event) = rx.recv().await {
            let chunk = match event {
                TurnEvent::TextDelta(text) => Some(A2aChunk::TextDelta { text }),
                TurnEvent::ToolStart { name, .. } => Some(A2aChunk::ToolCall { name: name.clone(), summary: format!("Starting {}", name) }),
                TurnEvent::ToolResult { name, summary, .. } => Some(A2aChunk::ToolResult { name, summary }),
                TurnEvent::TurnComplete { .. } => Some(A2aChunk::Done),
                TurnEvent::Error(msg) => Some(A2aChunk::Error { message: msg }),
                _ => None,
            };

            if let Some(c) = chunk
                && let Ok(json) = serde_json::to_string(&c)
            {
                yield Ok::<Event, std::convert::Infallible>(Event::default().data(json));
            }
        }
    };

    Sse::new(stream).into_response()
}
