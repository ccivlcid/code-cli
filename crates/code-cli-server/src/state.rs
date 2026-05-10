//! Shared server state + idle-engine pruning.
//!
//! `ServerState` is the only piece of mutable state the axum handlers
//! see. Its `engines` map keeps an `Arc<Engine>` per active session for
//! multi-turn REST conversations; `prune_idle_engines` walks the map on
//! a schedule, persists each idle engine to disk, and drops the in-memory
//! handle so long-running daemons don't leak engines forever.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, RwLock};

use code_cli_core::session::Session;
use code_cli_core::{AppConfig, Engine};
use code_cli_provider::LlmProvider;
use code_cli_tools::ToolRegistry;

/// Default idle timeout before an in-memory engine is saved + evicted.
/// Override with the `CODE_CLI_ENGINE_IDLE_MINS` env var.
const DEFAULT_ENGINE_IDLE_MINS: u64 = 30;

/// Background prune cadence — fires this often regardless of activity.
const PRUNE_INTERVAL_SECS: u64 = 300;

/// One slot in the in-memory engine pool. The `last_access` stamp is updated
/// every time `get_engine` hands out the engine; the prune task evicts entries
/// older than `engine_idle_timeout` after persisting them to disk.
pub(crate) struct EngineEntry {
    pub(crate) engine: Arc<Engine>,
    pub(crate) last_access: Mutex<Instant>,
}

pub(crate) struct ServerState {
    pub(crate) provider: Arc<dyn LlmProvider>,
    pub(crate) registry: Arc<ToolRegistry>,
    pub(crate) config: AppConfig,
    pub(crate) agent_runtime: code_cli_core::agent_tool::AgentRuntime,
    pub(crate) provider_name: String,
    pub(crate) cwd: String,
    /// Bearer token required on every request when set. `None` disables auth
    /// (only safe on localhost binds).
    pub(crate) auth_token: Option<String>,
    /// Session-based engine pool for multi-turn REST conversations.
    pub(crate) engines: RwLock<HashMap<String, EngineEntry>>,
    /// Idle engines older than this are saved + evicted by the prune task.
    /// Long-running daemons would otherwise leak one engine per touched
    /// session forever.
    pub(crate) engine_idle_timeout: Duration,
}

impl ServerState {
    pub(crate) async fn get_engine(&self, session_id: &str) -> Arc<Engine> {
        {
            let engines = self.engines.read().await;
            if let Some(entry) = engines.get(session_id) {
                *entry.last_access.lock().await = Instant::now();
                return entry.engine.clone();
            }
        }

        let mut engine = Engine::new_with_agent_runtime(
            self.provider.clone(),
            self.registry.clone(),
            &self.config,
            std::path::PathBuf::from(&self.cwd),
            self.agent_runtime.clone(),
        );
        if let Ok(session) = Session::load(session_id) {
            let _ = engine.load_session(&session).await;
        } else {
            engine.tool_ctx.write().await.session_id = session_id.to_string();
        }
        let engine = Arc::new(engine);
        self.engines.write().await.insert(
            session_id.to_string(),
            EngineEntry {
                engine: engine.clone(),
                last_access: Mutex::new(Instant::now()),
            },
        );
        engine
    }

    pub(crate) async fn engine_snapshot(
        &self,
        session_id: &str,
        engine: &Arc<Engine>,
    ) -> serde_json::Value {
        let ctx = engine.tool_ctx.read().await;
        serde_json::json!({
            "id": session_id,
            "provider": self.provider_name,
            "model": engine.current_model(),
            "cwd": ctx.cwd.display().to_string(),
            "message_count": engine.message_count().await,
            "created_at": chrono::Utc::now(),
            "updated_at": chrono::Utc::now(),
        })
    }

    pub(crate) async fn memory_session_ids(&self) -> Vec<(String, Arc<Engine>)> {
        self.engines
            .read()
            .await
            .iter()
            .map(|(id, entry)| (id.clone(), entry.engine.clone()))
            .collect()
    }

    /// Save + evict any engine that has been idle longer than
    /// `engine_idle_timeout`. Save errors are logged but don't block the
    /// eviction — keeping a stale handle around just to retry later would
    /// defeat the leak fix.
    pub(crate) async fn prune_idle_engines(&self) {
        let now = Instant::now();
        let victims: Vec<(String, Arc<Engine>)> = {
            let engines = self.engines.read().await;
            let mut out = Vec::new();
            for (id, entry) in engines.iter() {
                let last = *entry.last_access.lock().await;
                if now.saturating_duration_since(last) > self.engine_idle_timeout {
                    out.push((id.clone(), entry.engine.clone()));
                }
            }
            out
        };
        if victims.is_empty() {
            return;
        }
        for (id, engine) in &victims {
            let model = engine.current_model().to_string();
            if let Err(e) = engine
                .save_session(&self.provider_name, &model, &self.cwd, &[], 0)
                .await
            {
                tracing::warn!("Failed to save engine {} before eviction: {}", id, e);
            }
        }
        let mut engines = self.engines.write().await;
        for (id, _) in &victims {
            engines.remove(id);
        }
        tracing::info!(
            "Pruned {} idle engine(s) (idle > {:?})",
            victims.len(),
            self.engine_idle_timeout
        );
    }
}

pub(crate) fn engine_idle_timeout_from_env() -> Duration {
    let mins = std::env::var("CODE_CLI_ENGINE_IDLE_MINS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_ENGINE_IDLE_MINS);
    Duration::from_secs(mins * 60)
}

/// Spawn a background task that periodically calls `prune_idle_engines`. The
/// task holds an `Arc<ServerState>`, so it lives as long as the server's
/// state — which in normal use means until `run()` returns and its caller
/// drops the runtime.
pub(crate) fn spawn_prune_task(state: Arc<ServerState>) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(PRUNE_INTERVAL_SECS);
        loop {
            tokio::time::sleep(interval).await;
            state.prune_idle_engines().await;
        }
    });
}
