//! Session-management and prompt-state methods on [`super::Engine`].

use std::sync::Arc;

use super::{Engine, SessionLoadReport, prompt::build_system_prompt};
use crate::session::{Session, sanitize_messages_for_save};

impl Engine {
    /// Replace the current message history and restore safe session metadata.
    pub async fn load_session(&mut self, session: &Session) -> SessionLoadReport {
        let mut report = SessionLoadReport::default();
        let provider_matches =
            session.provider.is_empty() || session.provider == self.provider.name();
        if !provider_matches {
            report.provider_mismatch =
                Some((self.provider.name().to_string(), session.provider.clone()));
        }
        let previous_model = self.model.clone();
        report.model_mismatch = self.restore_session_model(session, provider_matches);
        report.model_changed = previous_model != self.model;
        self.restore_session_tool_context(session, &mut report)
            .await;
        let mut messages = self.messages.lock().await;
        *messages = session.messages.clone();
        report
    }

    fn restore_session_model(
        &mut self,
        session: &Session,
        provider_matches: bool,
    ) -> Option<(String, String)> {
        if session.model.is_empty() || session.model == self.model {
            return None;
        }
        if provider_matches {
            self.set_model(session.model.clone());
            return None;
        }
        Some((self.model.clone(), session.model.clone()))
    }

    async fn restore_session_tool_context(
        &mut self,
        session: &Session,
        report: &mut SessionLoadReport,
    ) {
        let mut ctx = self.tool_ctx.write().await;
        report.session_id_changed = ctx.session_id != session.id;
        ctx.session_id = session.id.clone();
        if !session.cwd.is_empty() {
            let cwd = std::path::PathBuf::from(&session.cwd);
            report.cwd_changed = ctx.cwd != cwd;
            ctx.cwd = cwd;
        }
        drop(ctx);
        if report.cwd_changed {
            self.reload_project_context_for_current_cwd();
        }
    }

    pub(super) fn reload_project_context_for_current_cwd(&mut self) {
        let Ok(ctx) = self.tool_ctx.try_read() else {
            return;
        };
        let cwd = ctx.cwd.clone();
        drop(ctx);
        self.memory = crate::memory::ProjectMemory::load(&cwd);
        self.project_config = crate::project_config::ProjectConfig::load(&cwd);
        self.rebuild_system_prompt();
        let graph = Arc::clone(&self.graph);
        tokio::spawn(async move {
            graph.bump_generation_and_set_root(cwd).await;
        });
    }

    /// Save current session to `~/.code-cli/sessions/{session_id}.json`.
    ///
    /// `tool_use_count` is a flat list of `(tool_name, call_count)` pairs
    /// accumulated by the caller (typically the TUI's
    /// `app.session_tool_counts`). Pass `&[]` from runtimes that do not
    /// track per-call telemetry; the resulting session simply has an
    /// empty map.
    ///
    /// `grep_before_graph_in_turn` carries the cumulative anti-pattern
    /// counter from `app.grep_before_graph_in_turn` so resumed sessions
    /// keep their tally. Pass `0` from runtimes without that telemetry.
    pub async fn save_session(
        &self,
        provider_name: &str,
        model: &str,
        cwd: &str,
        tool_use_count: &[(String, u32)],
        grep_before_graph_in_turn: u32,
    ) -> anyhow::Result<()> {
        let session_id = self.tool_ctx.read().await.session_id.clone();
        let messages = self.messages.lock().await;
        let mut session = Session::new(&session_id, provider_name, model, cwd);
        session.messages = sanitize_messages_for_save(&messages);
        session.updated_at = chrono::Utc::now();
        session.tool_use_count = tool_use_count.iter().cloned().collect();
        session.grep_before_graph_in_turn = grep_before_graph_in_turn;
        session.save()
    }

    /// Manually compact the conversation history.
    /// Returns `(tokens_before, tokens_after)`.
    pub async fn compact(&self) -> anyhow::Result<(usize, usize)> {
        let snapshot = self.messages.lock().await.clone();
        let compacted = crate::compaction::compact_messages(
            &snapshot,
            &self.provider,
            &self.model,
            crate::compaction::AUTO_COMPACT_KEEP_RECENT,
        )
        .await?;
        let mut current = self.messages.lock().await;
        let before = crate::compaction::estimate_tokens(&current);
        let merged = crate::compaction::merge_compaction_result(&snapshot, compacted, &current)
            .ok_or_else(|| anyhow::anyhow!("conversation changed during compaction"))?;
        let after = crate::compaction::estimate_tokens(&merged);
        *current = merged;
        Ok((before, after))
    }

    /// Remember a fact for this project. Updates the system prompt immediately.
    pub fn remember(&mut self, key: &str, value: &str) -> anyhow::Result<()> {
        self.memory.remember(key, value)?;
        self.rebuild_system_prompt();
        Ok(())
    }

    /// Forget a fact for this project. Updates the system prompt immediately.
    /// Returns `true` if the key existed.
    pub fn forget(&mut self, key: &str) -> bool {
        let removed = self.memory.forget(key);
        if removed {
            self.rebuild_system_prompt();
        }
        removed
    }

    /// Update the response language and rebuild system prompt.
    pub fn set_language(&mut self, language: &str) {
        self.language = language.to_string();
        self.rebuild_system_prompt();
    }

    /// Rebuild the system prompt from every source.
    pub(super) fn rebuild_system_prompt(&mut self) {
        let Ok(ctx) = self.tool_ctx.try_read() else {
            return;
        };
        self.system_prompt = build_system_prompt(&ctx.cwd, &self.language);
        self.system_prompt
            .push_str(&self.memory.format_for_prompt());
        self.system_prompt
            .push_str(&self.project_config.format_for_prompt());
        self.system_prompt.push_str(&self.prompt_enrichment);
        self.system_prompt.push_str(&self.skill_catalog_section);
        self.system_prompt.push_str(&self.active_skills_section);
    }
}
