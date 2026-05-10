//! In-process ACP bridge.
//!
//! When the pen-pwa dashboard issues `command=code-cli`, the pen-server
//! invokes this factory instead of spawning a fresh `code-cli` child binary.
//! Saves ~150-500 ms of per-message process boot on Windows and lets a
//! single WebSocket reuse engine state across follow-up turns.

use std::path::PathBuf;
use std::sync::Arc;

use code_cli_core::AppConfig;
use code_cli_core::Engine;
use code_cli_core::agent_tool::AgentRuntime;
use code_cli_core::query::TurnEvent;
use code_cli_index::GraphHandle;
use code_cli_tools::ToolRegistry;

use crate::print_mode::{format_acp_event, format_acp_init};

/// In-process ACP handler: when the dashboard sends `command=code-cli`,
/// pen-server skips spawning a child binary and drives a fresh `Engine`
/// instance directly through this factory.
pub(crate) struct CodeCliAcpFactory {
    pub(crate) config: AppConfig,
    pub(crate) provider: Arc<dyn code_cli_provider::LlmProvider>,
    pub(crate) registry: Arc<ToolRegistry>,
    pub(crate) agent_runtime: AgentRuntime,
    pub(crate) graph_handle: Arc<GraphHandle>,
    pub(crate) cwd: PathBuf,
    /// Pre-built session held between a `/ai/acp/check?command=code-cli`
    /// poll (which calls [`AcpInProcessHandler::warmup`]) and the next
    /// `/ai/acp` upgrade. Drained on first `open_session` and refilled
    /// only on the next `/check` so an idle dashboard doesn't keep an
    /// `Engine` alive forever.
    pub(crate) cached_session:
        tokio::sync::Mutex<Option<Box<dyn code_cli_pen_server::AcpInProcessSession + Send>>>,
}

impl CodeCliAcpFactory {
    async fn build_fresh_session(
        &self,
    ) -> Box<dyn code_cli_pen_server::AcpInProcessSession + Send> {
        let mut engine = Engine::new_with_agent_runtime(
            self.provider.clone(),
            self.registry.clone(),
            &self.config,
            self.cwd.clone(),
            self.agent_runtime.clone(),
        );
        {
            let mut ctx = engine.tool_ctx.write().await;
            // Dashboard chat doesn't have an interactive permission
            // dialogue — match the editor-server `--dangerously-skip-permissions`
            // contract that PWA users already agree to when they pick code-cli.
            ctx.permission_mode = code_cli_tools::PermissionMode::Bypass;
        }
        engine.attach_graph(self.graph_handle.clone());
        Box::new(CodeCliAcpSession {
            engine,
            session_id: uuid::Uuid::new_v4().to_string(),
            init_sent: false,
        })
    }
}

#[async_trait::async_trait]
impl code_cli_pen_server::AcpInProcessHandler for CodeCliAcpFactory {
    async fn open_session(&self) -> Box<dyn code_cli_pen_server::AcpInProcessSession + Send> {
        if let Some(s) = self.cached_session.lock().await.take() {
            return s;
        }
        self.build_fresh_session().await
    }

    async fn warmup(&self) {
        if self.cached_session.lock().await.is_some() {
            return;
        }
        let session = self.build_fresh_session().await;
        let mut slot = self.cached_session.lock().await;
        // open_session() may have raced and built its own; only fill
        // the slot if it's still empty so we don't stash a duplicate.
        if slot.is_none() {
            *slot = Some(session);
        }
    }
}

struct CodeCliAcpSession {
    engine: Engine,
    session_id: String,
    init_sent: bool,
}

#[async_trait::async_trait]
impl code_cli_pen_server::AcpInProcessSession for CodeCliAcpSession {
    async fn submit(&mut self, prompt: String, frames: tokio::sync::mpsc::UnboundedSender<String>) {
        if !self.init_sent {
            let _ = frames.send(format_acp_init(&self.session_id));
            self.init_sent = true;
        }
        let (mut rx, _perm_rx) = self.engine.submit(&prompt);
        let mut accumulated = String::new();
        while let Some(event) = rx.recv().await {
            let terminal = matches!(event, TurnEvent::TurnComplete { .. } | TurnEvent::Error(_));
            if let Some(line) = format_acp_event(&event, &self.session_id, &mut accumulated)
                && frames.send(line).is_err()
            {
                return;
            }
            if terminal {
                break;
            }
        }
    }
}
