//! Activity tab body.
//!
//! Shows consensus-stage / swarm-status cards, the current operation,
//! anything that needs attention, recent file/check activity, the
//! execution timeline (click-target list), and the recent-turns tail.

use code_cli_core::swarm::SwarmProgressStatus;
use ratatui::text::Line;

use crate::app::{SwarmAgentStatus, SwarmStatus};
use crate::{ActivityStatus, App, ConsensusKind, ConsensusStage, PendingPermission};

use super::super::i18n::ws_t;
use super::super::widgets::{
    activity_item_line, alert_line, check_line, check_summary_line, dim_line, file_line,
    file_summary_line, push_header, timeline_item_line, turn_line, warning_line,
};

const ACTIVITY_FILE_PREVIEW_ROWS: usize = 5;
const ACTIVITY_CHECK_PREVIEW_ROWS: usize = 5;

pub(in crate::render::side_panel) fn activity_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::with_capacity(32 + app.workspace.activity_items.len());
    // Reset the click-anchor before each render so a previous frame's
    // timeline offset does not leak into the next click if this tab is no
    // longer the active one.
    app.activity_timeline_start.set(None);
    app.activity_timeline_len.set(0);
    app.activity_retry_line.set(None);
    push_consensus_stage_card(&mut lines, app, width);
    push_swarm_status_card(&mut lines, app, width);
    push_current_operation(&mut lines, app, width);
    push_needs_attention(&mut lines, app, width);
    push_recent_files(&mut lines, app, width);
    push_recent_checks(&mut lines, app, width);
    push_execution_timeline(&mut lines, app, width);
    push_recent_turns(&mut lines, app, width);
    lines
}

fn push_consensus_stage_card(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    let Some(status) = &app.consensus_status else {
        return;
    };
    push_header(lines, consensus_title(app, status.kind));
    let stage = consensus_stage_number(status.stage);
    let label = format!("{} {stage}/3", ws_t(app, "stage"));
    lines.push(activity_item_line(
        consensus_stage_status(status.stage),
        &label,
        consensus_stage_detail(app, status.kind, status.stage),
        None,
        width,
    ));
    let subject_label = match status.kind {
        ConsensusKind::Plan => ws_t(app, "task"),
        ConsensusKind::Debug => ws_t(app, "bug"),
    };
    let subject = code_cli_core::compaction::truncate_utf8(&status.subject, 96);
    lines.push(dim_line(&format!("{subject_label}: {subject}"), width));
    let agents = format!(
        "{}: {}/{} {}, {} {}",
        ws_t(app, "agents"),
        status.completed_agents,
        status.total_agents,
        ws_t(app, "done_short"),
        status.failed_agents,
        ws_t(app, "failed")
    );
    lines.push(dim_line(&agents, width));
    lines.push(Line::default());
}

fn push_swarm_status_card(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    let Some(status) = &app.swarm_status else {
        return;
    };
    push_header(lines, ws_t(app, "subagent_progress"));
    let running = status
        .agents
        .iter()
        .filter(|agent| agent.status == SwarmProgressStatus::Started)
        .count();
    let detail = format!(
        "{}/{} {}, {} {}, {} {}",
        status.completed_tasks,
        status.total_tasks,
        ws_t(app, "done_short"),
        status.failed_tasks,
        ws_t(app, "failed"),
        running,
        ws_t(app, "running_short")
    );
    lines.push(activity_item_line(
        swarm_rollup_status(status.failed_tasks, running),
        ws_t(app, "tasks"),
        &detail,
        None,
        width,
    ));
    if has_retryable_failed_subagent(status) {
        app.activity_retry_line.set(Some(lines.len()));
        lines.push(dim_line(ws_t(app, "retry_subagents_hint"), width));
        lines.push(dim_line(ws_t(app, "detail_subagents_hint"), width));
    } else if has_direct_agent_failure(status) {
        lines.push(dim_line(ws_t(app, "direct_agent_retry_hint"), width));
    }

    for agent in status
        .agents
        .iter()
        .rev()
        .filter(|agent| agent.status == SwarmProgressStatus::Failed)
    {
        push_swarm_agent_line(lines, agent, width);
    }
    for agent in status
        .agents
        .iter()
        .rev()
        .filter(|agent| agent.status != SwarmProgressStatus::Failed)
        .take(4)
    {
        push_swarm_agent_line(lines, agent, width);
    }
    lines.push(Line::default());
}

fn push_swarm_agent_line(lines: &mut Vec<Line<'static>>, agent: &SwarmAgentStatus, width: usize) {
    let detail = agent
        .preview
        .as_ref()
        .map(|preview| format!("{} - {}", agent.task_label, preview))
        .unwrap_or_else(|| agent.task_label.clone());
    lines.push(timeline_item_line(
        swarm_agent_status(agent.status),
        &agent.agent_id,
        &detail,
        None,
        1,
        width,
    ));
}

fn has_retryable_failed_subagent(status: &SwarmStatus) -> bool {
    status
        .agents
        .iter()
        .any(|agent| agent.status == SwarmProgressStatus::Failed && agent.agent_id != "agent-tool")
}

fn has_direct_agent_failure(status: &SwarmStatus) -> bool {
    status
        .agents
        .iter()
        .any(|agent| agent.status == SwarmProgressStatus::Failed && agent.agent_id == "agent-tool")
}

fn swarm_rollup_status(failed: usize, running: usize) -> ActivityStatus {
    if failed > 0 {
        ActivityStatus::Error
    } else if running > 0 {
        ActivityStatus::Running
    } else {
        ActivityStatus::Success
    }
}

fn swarm_agent_status(status: SwarmProgressStatus) -> ActivityStatus {
    match status {
        SwarmProgressStatus::Started => ActivityStatus::Running,
        SwarmProgressStatus::Completed => ActivityStatus::Success,
        SwarmProgressStatus::Failed => ActivityStatus::Error,
    }
}

fn consensus_title(app: &App, kind: ConsensusKind) -> &'static str {
    match kind {
        ConsensusKind::Plan => ws_t(app, "plan_progress"),
        ConsensusKind::Debug => ws_t(app, "debug_progress"),
    }
}

fn consensus_stage_detail(app: &App, kind: ConsensusKind, stage: ConsensusStage) -> &'static str {
    match (kind, stage) {
        (ConsensusKind::Plan, ConsensusStage::Collecting) => ws_t(app, "collecting_plans"),
        (ConsensusKind::Debug, ConsensusStage::Collecting) => ws_t(app, "collecting_hypotheses"),
        (ConsensusKind::Plan, ConsensusStage::Synthesizing) => ws_t(app, "synthesizing_plan"),
        (ConsensusKind::Debug, ConsensusStage::Synthesizing) => ws_t(app, "synthesizing_debug"),
        (_, ConsensusStage::Done) => ws_t(app, "consensus_done"),
        (_, ConsensusStage::Failed) => ws_t(app, "consensus_failed"),
    }
}

fn consensus_stage_number(stage: ConsensusStage) -> usize {
    match stage {
        ConsensusStage::Collecting => 1,
        ConsensusStage::Synthesizing => 2,
        ConsensusStage::Done | ConsensusStage::Failed => 3,
    }
}

fn consensus_stage_status(stage: ConsensusStage) -> ActivityStatus {
    match stage {
        ConsensusStage::Collecting | ConsensusStage::Synthesizing => ActivityStatus::Running,
        ConsensusStage::Done => ActivityStatus::Success,
        ConsensusStage::Failed => ActivityStatus::Error,
    }
}

fn push_current_operation(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    push_header(lines, ws_t(app, "current_operation"));
    if let Some(perm) = &app.pending_permission {
        lines.push(activity_item_line(
            ActivityStatus::Running,
            ws_t(app, "permission"),
            &format!("{}: {}", ws_t(app, "permission_waiting"), perm.tool_name),
            None,
            width,
        ));
        lines.push(dim_line(&permission_summary(perm), width));
    } else if let Some(item) = app
        .workspace
        .activity_items
        .iter()
        .rev()
        .find(|item| item.status == ActivityStatus::Running)
    {
        lines.push(activity_item_line(
            item.status,
            &item.label,
            &item.detail,
            item.elapsed(),
            width,
        ));
    } else if let Some(tool) = &app.active_tool {
        let elapsed = app.tool_start_time.map(|t| t.elapsed());
        lines.push(activity_item_line(
            ActivityStatus::Running,
            tool,
            ws_t(app, "running"),
            elapsed,
            width,
        ));
    } else if app.is_streaming {
        lines.push(dim_line(ws_t(app, "waiting_model"), width));
    } else {
        lines.push(dim_line(ws_t(app, "idle"), width));
    }
}

fn push_needs_attention(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    if app.pending_permission.is_none() && app.workspace.last_error.is_none() {
        return;
    }
    lines.push(Line::default());
    push_header(lines, ws_t(app, "needs_attention"));
    if let Some(perm) = &app.pending_permission {
        lines.push(warning_line(
            &format!("{}: {}", ws_t(app, "permission_required"), perm.tool_name),
            width,
        ));
        lines.push(dim_line(&permission_summary(perm), width));
        lines.push(dim_line(ws_t(app, "permission_keys_hint"), width));
    }
    if let Some(error) = &app.workspace.last_error {
        lines.push(alert_line(error, width));
    }
}

fn push_recent_files(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, ws_t(app, "file_operations"));
    if app.workspace.file_activity.is_empty() {
        lines.push(dim_line(ws_t(app, "no_file_operations"), width));
        return;
    }

    lines.push(file_summary_line(app, width));
    for file in app
        .workspace
        .file_activity
        .iter()
        .rev()
        .take(ACTIVITY_FILE_PREVIEW_ROWS)
    {
        lines.push(file_line(file, width));
        if let Some(preview) = &file.preview {
            lines.push(dim_line(&format!("  {}", preview), width));
        }
    }
}

fn push_recent_checks(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, ws_t(app, "validation_checks"));
    if app.workspace.checks.is_empty() {
        lines.push(dim_line(ws_t(app, "no_check_commands"), width));
        return;
    }

    lines.push(check_summary_line(app, width));
    for check in app
        .workspace
        .checks
        .iter()
        .rev()
        .take(ACTIVITY_CHECK_PREVIEW_ROWS)
    {
        lines.push(check_line(check, width));
    }
}

fn push_execution_timeline(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, ws_t(app, "execution_timeline"));
    if app.workspace.activity_items.is_empty() {
        lines.push(dim_line(ws_t(app, "no_tool_activity"), width));
        return;
    }
    app.activity_timeline_start.set(Some(lines.len()));
    app.activity_timeline_len
        .set(app.workspace.activity_items.len());
    for (idx, item) in app.workspace.activity_items.iter().rev().enumerate() {
        lines.push(timeline_item_line(
            item.status,
            &item.label,
            &item.detail,
            item.elapsed(),
            idx,
            width,
        ));
    }
}

fn permission_summary(perm: &PendingPermission) -> String {
    permission_payload_target(&perm.payload)
        .or_else(|| first_non_empty_line(&perm.input_summary))
        .unwrap_or_else(|| "review permission request".to_string())
}

fn permission_payload_target(payload: &code_cli_tools::PermissionPayload) -> Option<String> {
    match payload {
        code_cli_tools::PermissionPayload::EditDiff { file_path, .. } => {
            Some(format!("edit {file_path}"))
        }
        code_cli_tools::PermissionPayload::WriteFile {
            file_path,
            is_overwrite,
            ..
        } => {
            let action = if *is_overwrite { "overwrite" } else { "write" };
            Some(format!("{action} {file_path}"))
        }
        code_cli_tools::PermissionPayload::None => None,
    }
}

fn first_non_empty_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToString::to_string)
}

fn push_recent_turns(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, ws_t(app, "recent_turns"));
    if app.workspace.completed_turns.is_empty() {
        lines.push(dim_line(ws_t(app, "no_completed_turns"), width));
        return;
    }
    for turn in app.workspace.completed_turns.iter().rev().take(4) {
        lines.push(turn_line(app, turn, width));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consensus_stage_numbers_match_plan_lifecycle() {
        assert_eq!(consensus_stage_number(ConsensusStage::Collecting), 1);
        assert_eq!(consensus_stage_number(ConsensusStage::Synthesizing), 2);
        assert_eq!(consensus_stage_number(ConsensusStage::Done), 3);
        assert_eq!(consensus_stage_number(ConsensusStage::Failed), 3);
    }

    #[test]
    fn consensus_stage_status_maps_to_workspace_status() {
        assert_eq!(
            consensus_stage_status(ConsensusStage::Collecting),
            ActivityStatus::Running
        );
        assert_eq!(
            consensus_stage_status(ConsensusStage::Synthesizing),
            ActivityStatus::Running
        );
        assert_eq!(
            consensus_stage_status(ConsensusStage::Done),
            ActivityStatus::Success
        );
        assert_eq!(
            consensus_stage_status(ConsensusStage::Failed),
            ActivityStatus::Error
        );
    }

    #[test]
    fn swarm_agent_status_maps_to_workspace_status() {
        assert_eq!(
            swarm_agent_status(SwarmProgressStatus::Started),
            ActivityStatus::Running
        );
        assert_eq!(
            swarm_agent_status(SwarmProgressStatus::Completed),
            ActivityStatus::Success
        );
        assert_eq!(
            swarm_agent_status(SwarmProgressStatus::Failed),
            ActivityStatus::Error
        );
    }

    #[test]
    fn swarm_rollup_prioritizes_failed_then_running() {
        assert_eq!(swarm_rollup_status(1, 1), ActivityStatus::Error);
        assert_eq!(swarm_rollup_status(0, 1), ActivityStatus::Running);
        assert_eq!(swarm_rollup_status(0, 0), ActivityStatus::Success);
    }

    #[test]
    fn permission_payload_target_summarizes_file_actions() {
        let edit = code_cli_tools::PermissionPayload::EditDiff {
            file_path: "src/main.rs".to_string(),
            old: "old".to_string(),
            new: "new".to_string(),
        };
        let write = code_cli_tools::PermissionPayload::WriteFile {
            file_path: "src/lib.rs".to_string(),
            contents: "new".to_string(),
            previous_contents: "old".to_string(),
            is_overwrite: true,
        };

        assert_eq!(
            permission_payload_target(&edit),
            Some("edit src/main.rs".to_string())
        );
        assert_eq!(
            permission_payload_target(&write),
            Some("overwrite src/lib.rs".to_string())
        );
        assert_eq!(
            permission_payload_target(&code_cli_tools::PermissionPayload::None),
            None
        );
    }

    #[test]
    fn first_non_empty_line_skips_blank_permission_summaries() {
        assert_eq!(
            first_non_empty_line("\n\n  Bash: cargo test\nmore"),
            Some("Bash: cargo test".to_string())
        );
        assert_eq!(first_non_empty_line("  \n\t"), None);
    }
}
