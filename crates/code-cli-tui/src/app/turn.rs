//! Turn notice and active-tool tracking. Set by stream handlers as a turn
//! progresses; cleared by reset/disconnect or when the notice's TTL elapses.

use super::{
    ConsensusKind, ConsensusStage, ConsensusStatus, InterviewPrompt, SwarmAgentStatus, SwarmStatus,
    TurnNotice, active_tool_fields, upsert_active_tool,
};
use crate::{ActivityStatus, App, StreamRenderState, Toast, WorkspaceState};

impl App {
    pub(crate) fn set_turn_notice(
        &mut self,
        status: ActivityStatus,
        title: impl Into<String>,
        detail: impl Into<String>,
        ttl: Option<std::time::Duration>,
    ) {
        self.turn_notice = Some(TurnNotice {
            status,
            title: title.into(),
            detail: detail.into(),
            expires_at: ttl.map(|ttl| std::time::Instant::now() + ttl),
        });
    }

    pub(crate) fn expire_turn_notice(&mut self) -> bool {
        if self.is_streaming {
            return false;
        }
        if let Some(notice) = &self.turn_notice
            && let Some(expires_at) = notice.expires_at
            && std::time::Instant::now() >= expires_at
        {
            self.turn_notice = None;
            return true;
        }
        false
    }

    pub(crate) fn start_interview_prompt(
        &mut self,
        spec_path: impl Into<String>,
        project_kind: impl Into<String>,
    ) {
        self.interview_prompt = Some(InterviewPrompt {
            spec_path: spec_path.into(),
            project_kind: project_kind.into(),
            header: None,
            question: None,
        });
    }

    pub(crate) fn clear_interview_question(&mut self) {
        if let Some(prompt) = &mut self.interview_prompt {
            prompt.header = None;
            prompt.question = None;
        }
    }

    pub(crate) fn update_interview_question_from_response(&mut self, assistant_text: &str) {
        let Some(prompt) = &mut self.interview_prompt else {
            return;
        };
        let Some((header, question)) = extract_interview_prompt(assistant_text) else {
            return;
        };
        prompt.header = header;
        prompt.question = Some(question);
    }

    pub(crate) fn start_consensus_status(
        &mut self,
        kind: ConsensusKind,
        subject: impl Into<String>,
        total_agents: usize,
    ) {
        self.consensus_status = Some(ConsensusStatus {
            kind,
            stage: ConsensusStage::Collecting,
            subject: subject.into(),
            completed_agents: 0,
            failed_agents: 0,
            total_agents,
            expires_at: None,
        });
    }

    pub(crate) fn set_consensus_stage(
        &mut self,
        stage: ConsensusStage,
        completed_agents: usize,
        failed_agents: usize,
        ttl: Option<std::time::Duration>,
    ) {
        let Some(status) = &mut self.consensus_status else {
            return;
        };
        status.stage = stage;
        status.completed_agents = completed_agents;
        status.failed_agents = failed_agents;
        status.expires_at = ttl.map(|ttl| std::time::Instant::now() + ttl);
    }

    pub(crate) fn expire_consensus_status(&mut self) -> bool {
        let Some(status) = &self.consensus_status else {
            return false;
        };
        let Some(expires_at) = status.expires_at else {
            return false;
        };
        if std::time::Instant::now() < expires_at {
            return false;
        }
        self.consensus_status = None;
        true
    }

    pub(crate) fn start_swarm_status(&mut self, total_tasks: usize) {
        self.swarm_status = Some(SwarmStatus {
            total_tasks,
            completed_tasks: 0,
            failed_tasks: 0,
            agents: Vec::new(),
            expires_at: None,
        });
    }

    pub(crate) fn update_swarm_status(&mut self, event: &code_cli_core::swarm::SwarmProgressEvent) {
        let Some(status) = &mut self.swarm_status else {
            return;
        };
        if let Some(agent) = status
            .agents
            .iter_mut()
            .find(|agent| agent.agent_id == event.agent_id && agent.task_id == event.task_id)
        {
            agent.task_label = event.task_label.clone();
            agent.status = event.status;
            agent.preview = event.preview.clone();
        } else {
            status.agents.push(SwarmAgentStatus {
                agent_id: event.agent_id.clone(),
                task_id: event.task_id.clone(),
                task_label: event.task_label.clone(),
                status: event.status,
                preview: event.preview.clone(),
            });
        }
        status.completed_tasks = status
            .agents
            .iter()
            .filter(|agent| agent.status == code_cli_core::swarm::SwarmProgressStatus::Completed)
            .count();
        status.failed_tasks = status
            .agents
            .iter()
            .filter(|agent| agent.status == code_cli_core::swarm::SwarmProgressStatus::Failed)
            .count();
        status.expires_at = None;
    }

    pub(crate) fn finish_swarm_status(
        &mut self,
        completed_tasks: usize,
        failed_tasks: usize,
        ttl: std::time::Duration,
    ) {
        let Some(status) = &mut self.swarm_status else {
            return;
        };
        status.completed_tasks = completed_tasks;
        status.failed_tasks = failed_tasks;
        status.expires_at = if failed_tasks > 0 {
            None
        } else {
            Some(std::time::Instant::now() + ttl)
        };
    }

    pub(crate) fn expire_swarm_status(&mut self) -> bool {
        let Some(status) = &self.swarm_status else {
            return false;
        };
        let Some(expires_at) = status.expires_at else {
            return false;
        };
        if std::time::Instant::now() < expires_at {
            return false;
        }
        self.swarm_status = None;
        true
    }

    /// Drop any `/plan --review` pending state so a follow-up `/run` cannot
    /// execute a stale synthesis after the conversation context that
    /// produced it is gone (`/clear`, session resume, Ctrl+C, stream
    /// disconnect, swarm failure). Pending state is meaningful only while
    /// the originating context is still in scope.
    pub(crate) fn clear_pending_consensus_review(&mut self) {
        self.consensus_review_mode = false;
        self.pending_consensus_synthesis = None;
        self.pending_consensus_task = None;
    }

    /// Clear background task state.
    pub(crate) fn finish_background(&mut self) {
        let prev_label = std::mem::take(&mut self.bg_tasks.general_label);
        // Auto-toast on completion when no caller already set one (e.g.
        // McpDone sets "settings saved" first; we don't want to overwrite).
        // Empty labels — happens for callers that never set general_label —
        // produce no toast either, so idle-completion paths stay silent.
        if let Some(message) = format_completion_toast(&prev_label)
            && self.toast.is_none()
        {
            self.toast = Some(Toast::new(message, std::time::Duration::from_secs(3)));
        }
        self.bg_tasks.general_rx = None;
        self.bg_tasks.general_cancel = None;
        self.perm_rx = None;
        self.pending_permission = None;
        self.ask_user_rx = None;
        self.pending_ask_user = None;
    }

    pub(crate) fn cancel_background(&mut self) -> bool {
        let Some(cancel) = &self.bg_tasks.general_cancel else {
            return false;
        };
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.bg_tasks.general_label = "Stopping background task...".to_string();
        self.pending_permission = None;
        self.pending_ask_user = None;
        true
    }

    pub(crate) fn begin_active_tool(&mut self, id: &str, name: &str) {
        let started_at = std::time::Instant::now();
        upsert_active_tool(&mut self.active_tools, id, name, started_at);
        self.sync_active_tool_fields();
    }

    pub(crate) fn finish_active_tool(
        &mut self,
        id: &str,
        name: &str,
    ) -> Option<std::time::Duration> {
        let index = self
            .active_tools
            .iter()
            .position(|tool| tool.id == id)
            .or_else(|| self.active_tools.iter().position(|tool| tool.name == name))?;
        let elapsed = self.active_tools.remove(index).started_at.elapsed();
        self.sync_active_tool_fields();
        Some(elapsed)
    }

    pub(crate) fn clear_active_tools(&mut self) {
        self.active_tools.clear();
        self.sync_active_tool_fields();
    }

    pub(crate) fn reset_workspace_runtime(&mut self) {
        let side_panel_visible = self.workspace.side_panel_visible;
        let active_tab = self.workspace.active_tab;
        self.workspace = WorkspaceState::new();
        self.workspace.side_panel_visible = side_panel_visible;
        self.workspace.active_tab = active_tab;
        self.clear_active_tools();
        self.pending_tool_inputs.clear();
        self.turn_tool_counts.clear();
        self.streaming_cache.response.clear();
        self.current_thinking.clear();
        self.queued_message = None;
        self.queued_submit_frame = 0;
        self.turn_notice = None;
        self.tool_outputs.clear();
        self.overlays.tool_output_viewer = None;
        self.consensus_status = None;
        self.swarm_status = None;
        self.plan_pipeline = None;
        self.pending_decision = None;
        self.interview_prompt = None;
    }

    pub(crate) fn reset_conversation_runtime(&mut self) {
        self.messages.clear();
        self.render_cache.lines.clear();
        self.render_cache.tool_ids.clear();
        self.render_cache.change_targets.clear();
        self.render_cache.line_heights.clear();
        self.message_tool_targets.borrow_mut().clear();
        self.message_change_targets.borrow_mut().clear();
        self.reset_workspace_runtime();
        self.streaming_cache.stable_len = 0;
        self.streaming_cache.stable_lines.clear();
        self.streaming_cache.stable_line_heights.clear();
        self.streaming_cache.render_state = StreamRenderState::default();
        self.session_tool_counts.clear();
        self.grep_before_graph_in_turn = 0;
        self.conversation_search = None;
        self.selection = None;
        self.overlays.changes_viewer = None;
        self.overlays.file_viewer = None;
        self.consensus_workflow = None;
        self.consensus_status = None;
        self.clear_pending_consensus_review();
        self.swarm_status = None;
        self.ralph_loop = None;
        self.plan_pipeline = None;
        self.pending_decision = None;
        self.bg_tasks.general_rx = None;
        self.bg_tasks.general_label.clear();
        self.perm_rx = None;
        self.pending_permission = None;
        self.ask_user_rx = None;
        self.pending_ask_user = None;
        self.interview_prompt = None;
        self.turn_start = None;
        self.last_input_tokens = 0;
        self.last_output_tokens = 0;
        self.stream_usage = None;
        self.unseen_messages = 0;
        self.auto_scroll = true;
    }

    fn sync_active_tool_fields(&mut self) {
        let (active_tool, tool_start_time) = active_tool_fields(&self.active_tools);
        self.active_tool = active_tool;
        self.tool_start_time = tool_start_time;
    }
}

fn extract_interview_prompt(assistant_text: &str) -> Option<(Option<String>, String)> {
    let lines = assistant_text.lines().collect::<Vec<_>>();
    let header_idx = last_interview_header_index(&lines);
    let question_idx = header_idx
        .and_then(|idx| last_question_line_index_from(&lines, idx))
        .or_else(|| header_idx.and_then(|idx| first_prompt_line_after_header(&lines, idx)))
        .or_else(|| last_question_line_index_from(&lines, 0))?;
    let header = header_idx
        .and_then(|idx| interview_header_line(lines[idx]))
        .map(ToString::to_string);
    let question = collect_question_block(&lines, question_idx);
    if question.trim().is_empty() {
        None
    } else {
        Some((header, question))
    }
}

fn last_interview_header_index(lines: &[&str]) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .rev()
        .find(|(_, line)| interview_header_line(line).is_some())
        .map(|(idx, _)| idx)
}

fn last_question_line_index_from(lines: &[&str], start: usize) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .skip(start)
        .rev()
        .find(|(_, line)| is_question_line(line.trim()))
        .map(|(idx, _)| idx)
}

fn first_prompt_line_after_header(lines: &[&str], header_idx: usize) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .skip(header_idx.saturating_add(1))
        .find(|(_, line)| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !is_new_section_boundary(trimmed)
        })
        .map(|(idx, _)| idx)
}

fn interview_header_line(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if trimmed.starts_with("Round ") && trimmed.contains("Ambiguity:") {
        Some(trimmed)
    } else {
        None
    }
}

fn is_question_line(line: &str) -> bool {
    let trimmed = line
        .trim_matches(|c| matches!(c, '"' | '\'' | '`' | '*' | ' ' | '\t'))
        .trim();
    trimmed.ends_with('?')
        || trimmed.ends_with('？')
        || trimmed.ends_with("나요")
        || trimmed.ends_with("습니까")
        || trimmed.ends_with("까요")
}

fn collect_question_block(lines: &[&str], start: usize) -> String {
    let mut out = Vec::new();
    for line in &lines[start..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !out.is_empty() {
                out.push(String::new());
            }
            continue;
        }
        if !out.is_empty() && is_new_section_boundary(trimmed) {
            break;
        }
        out.push(trim_interview_quote(trimmed).to_string());
    }
    trim_blank_edges(out).join("\n")
}

fn is_new_section_boundary(line: &str) -> bool {
    line.starts_with("Round ")
        || line.starts_with('|')
        || line.starts_with("```")
        || line.starts_with("## ")
        || line.starts_with("[tool:")
}

fn trim_interview_quote(line: &str) -> &str {
    line.trim_matches(|c| matches!(c, '"' | '\'' | '`')).trim()
}

fn trim_blank_edges(mut lines: Vec<String>) -> Vec<String> {
    while lines.first().is_some_and(|line| line.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    lines
}

/// Build the auto-toast text shown when a background task completes. The
/// trailing ellipsis / period that running labels usually carry is dropped
/// so "Compacting conversation..." reads as "✓ Compacting conversation"
/// rather than "✓ Compacting conversation...". Returns `None` for empty
/// or whitespace-only labels — the toast is meaningless without context.
fn format_completion_toast(prev_label: &str) -> Option<String> {
    let trimmed = prev_label.trim().trim_end_matches(['.', '\u{2026}', ' ']);
    if trimmed.is_empty() {
        return None;
    }
    Some(format!("\u{2713} {trimmed}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_completion_toast_strips_trailing_dots_and_prepends_check() {
        assert_eq!(
            format_completion_toast("Compacting conversation...").as_deref(),
            Some("\u{2713} Compacting conversation")
        );
        assert_eq!(
            format_completion_toast("Stopping background task...").as_deref(),
            Some("\u{2713} Stopping background task")
        );
    }

    #[test]
    fn format_completion_toast_passes_through_labels_without_dots() {
        assert_eq!(
            format_completion_toast("Running 3 sub-agents").as_deref(),
            Some("\u{2713} Running 3 sub-agents")
        );
    }

    #[test]
    fn format_completion_toast_returns_none_for_empty_or_whitespace() {
        assert!(format_completion_toast("").is_none());
        assert!(format_completion_toast("   ").is_none());
        assert!(format_completion_toast("...").is_none());
    }

    #[test]
    fn format_completion_toast_handles_unicode_ellipsis() {
        assert_eq!(
            format_completion_toast("Loading\u{2026}").as_deref(),
            Some("\u{2713} Loading")
        );
    }

    #[test]
    fn extract_interview_prompt_keeps_question_and_options() {
        let text = "Round 1 | Targeting: Goal Clarity | Why: broad | Ambiguity: 100%\n\
            \"Which analysis direction is closest?\"\n\n\
            1. Code structure\n\
            2. Performance\n\
            3. Logs";

        let (header, question) = extract_interview_prompt(text).unwrap();

        assert_eq!(
            header.as_deref(),
            Some("Round 1 | Targeting: Goal Clarity | Why: broad | Ambiguity: 100%")
        );
        assert!(question.contains("Which analysis direction is closest?"));
        assert!(question.contains("1. Code structure"));
        assert!(question.contains("3. Logs"));
    }

    #[test]
    fn extract_interview_prompt_uses_last_question_after_table() {
        let text = "| Dimension | Score |\n\
            | Goal | 0.3 |\n\n\
            Round 2 | Targeting: Constraints | Why: unclear | Ambiguity: 70%\n\
            What constraint matters most?\n\n\
            - latency\n\
            - cost";

        let (_, question) = extract_interview_prompt(text).unwrap();

        assert!(question.starts_with("What constraint matters most?"));
        assert!(question.contains("- cost"));
        assert!(!question.contains("| Dimension |"));
    }

    #[test]
    fn extract_interview_prompt_falls_back_to_round_body_without_question_mark() {
        let text = "Round 2 | Targeting: Success Criteria | Why: output shape matters | Ambiguity: 76.0%\n\
            코드 구조 및 의존성 분석 결과를 사용자가 어떤 형태로 확인하기를 원하시나요\n\
            1. 터미널 내 텍스트/트리 출력\n\
            2. TUI 상호작용\n\
            3. 그래프 시각화 포맷";

        let (header, question) = extract_interview_prompt(text).unwrap();

        assert_eq!(
            header.as_deref(),
            Some(
                "Round 2 | Targeting: Success Criteria | Why: output shape matters | Ambiguity: 76.0%"
            )
        );
        assert!(question.starts_with("코드 구조"));
        assert!(question.contains("2. TUI"));
    }
}
