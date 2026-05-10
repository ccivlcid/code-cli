//! WorkspaceState: state machine for the right-side developer panel.
//!
//! Tracks tool activity, file changes, check commands, and per-turn summaries.
//! Stream and input handlers are the only mutators; renderers read directly.

use std::time::{Duration, Instant};

use super::file_activity::{file_activity_from_tool, summarize_files, tool_input_fingerprint};
use super::graph_activity::{graph_activity_from_start, trim_graph_activity};
use super::helpers::{is_check_command, trim_vec_front, turn_label};
use super::types::{
    ActivityItem, ActivityStatus, CheckActivity, FileAction, FileActivity, GraphActivity,
    SidePanelTab, TurnSummary,
};

pub(crate) struct WorkspaceState {
    pub(crate) side_panel_visible: bool,
    pub(crate) active_tab: SidePanelTab,
    pub(crate) side_panel_scroll: u16,
    pub(crate) activity_items: Vec<ActivityItem>,
    pub(crate) file_activity: Vec<FileActivity>,
    pub(crate) checks: Vec<CheckActivity>,
    pub(crate) graph_activity: Vec<GraphActivity>,
    pub(crate) completed_turns: Vec<TurnSummary>,
    pub(crate) active_activity_id: Option<u64>,
    next_activity_id: u64,
    turn_started_at: Option<Instant>,
    pub(crate) last_error: Option<String>,
}

impl WorkspaceState {
    /// Bumped from 50 to 200 so a long session's full execution timeline
    /// stays scrollable in the Activity tab. The previous cap silently
    /// dropped the oldest entries once 50 fired, hiding context the user
    /// needed when reviewing a 70-90 step turn.
    const MAX_ACTIVITY: usize = 200;
    const MAX_FILES: usize = 80;
    const MAX_CHECKS: usize = 25;
    const MAX_GRAPH: usize = 20;
    const MAX_TURNS: usize = 20;
    const ACTIVITY_FILE_PREVIEW_ROWS: usize = 5;
    const ACTIVITY_CHECK_PREVIEW_ROWS: usize = 5;

    pub(crate) fn new() -> Self {
        Self {
            side_panel_visible: true,
            active_tab: SidePanelTab::Activity,
            side_panel_scroll: 0,
            activity_items: Vec::new(),
            file_activity: Vec::new(),
            checks: Vec::new(),
            graph_activity: Vec::new(),
            completed_turns: Vec::new(),
            active_activity_id: None,
            next_activity_id: 1,
            turn_started_at: None,
            last_error: None,
        }
    }

    pub(crate) fn begin_turn(&mut self) {
        self.turn_started_at = Some(Instant::now());
        self.active_activity_id = None;
        self.side_panel_scroll = 0;
        self.file_activity.clear();
        self.last_error = None;
        for item in &mut self.activity_items {
            if item.status == ActivityStatus::Running {
                item.finish(
                    ActivityStatus::Interrupted,
                    "replaced by new turn".to_string(),
                );
            }
        }
        for check in &mut self.checks {
            if check.status == ActivityStatus::Running {
                check.status = ActivityStatus::Interrupted;
                check.summary = "replaced by new turn".to_string();
                check.finished_at = Some(Instant::now());
            }
        }
        for graph in &mut self.graph_activity {
            if graph.status == ActivityStatus::Running {
                graph.status = ActivityStatus::Interrupted;
            }
        }
    }

    pub(crate) fn record_tool_start(
        &mut self,
        tool_use_id: &str,
        name: &str,
        display: &str,
        input: &serde_json::Value,
    ) {
        let id = self.next_id();
        self.active_activity_id = Some(id);
        self.activity_items.push(ActivityItem::running(
            id,
            tool_use_id.to_string(),
            name.to_string(),
            display.to_string(),
            Some(tool_input_fingerprint(input)),
        ));
        self.trim_activity();

        if let Some(mut file) = file_activity_from_tool(name, input) {
            file.tool_use_id = Some(tool_use_id.to_string());
            self.upsert_file_activity(file, ActivityStatus::Running);
        }
        if name == "GraphQuery" {
            self.graph_activity
                .push(graph_activity_from_start(tool_use_id, input));
            trim_graph_activity(&mut self.graph_activity, Self::MAX_GRAPH);
        }
        if name == "Bash"
            && let Some(command) = input.get("command").and_then(|value| value.as_str())
            && is_check_command(command)
        {
            self.checks.push(CheckActivity {
                tool_use_id: Some(tool_use_id.to_string()),
                command: command.to_string(),
                status: ActivityStatus::Running,
                summary: String::new(),
                started_at: Instant::now(),
                finished_at: None,
            });
            trim_vec_front(&mut self.checks, Self::MAX_CHECKS);
        }
    }

    pub(crate) fn record_tool_result_with_input(
        &mut self,
        tool_use_id: Option<&str>,
        tool_name: &str,
        summary: &str,
        is_error: bool,
        input: Option<&serde_json::Value>,
    ) {
        let status = if is_error {
            ActivityStatus::Error
        } else {
            ActivityStatus::Success
        };
        let result_fingerprint = input.map(tool_input_fingerprint);
        if let Some(item) =
            self.match_running_activity(tool_use_id, tool_name, result_fingerprint.as_deref())
        {
            item.finish(status, summary.to_string());
        } else if let Some(id) = self.active_activity_id
            && let Some(item) = self
                .activity_items
                .iter_mut()
                .find(|item| item.id == id && item.status == ActivityStatus::Running)
        {
            item.finish(status, summary.to_string());
        }
        self.refresh_active_activity();

        if let Some(file) = self.running_file_for_result(tool_use_id, tool_name, input) {
            file.last_status = status;
            if !summary.is_empty() {
                file.detail = Some(summary.to_string());
            }
        }

        if tool_name == "Bash" {
            let command =
                input.and_then(|input| input.get("command").and_then(|value| value.as_str()));
            let check = if let Some(tool_use_id) = tool_use_id {
                self.checks.iter_mut().rev().find(|check| {
                    check.status == ActivityStatus::Running
                        && check.tool_use_id.as_deref() == Some(tool_use_id)
                })
            } else if let Some(command) = command {
                self.checks.iter_mut().rev().find(|check| {
                    check.status == ActivityStatus::Running && check.command == command
                })
            } else {
                self.checks
                    .iter_mut()
                    .rev()
                    .find(|check| check.status == ActivityStatus::Running)
            };
            if let Some(check) = check {
                check.status = status;
                check.summary = summary.to_string();
                check.finished_at = Some(Instant::now());
            }
        }
        if tool_name == "GraphQuery" {
            self.record_graph_result(tool_use_id, summary, is_error, input);
        }

        if is_error {
            self.last_error = Some(summary.to_string());
        }
    }

    pub(crate) fn record_error(&mut self, message: &str) {
        self.last_error = Some(message.to_string());
        self.record_info_with_status("Error", message, ActivityStatus::Error);
    }

    pub(crate) fn record_info(&mut self, label: &str, detail: &str) {
        self.record_info_with_status(label, detail, ActivityStatus::Info);
    }

    pub(crate) fn record_verify_outcome(
        &mut self,
        command: &str,
        iteration: u32,
        max_iterations: u32,
        outcome: &code_cli_core::verify::VerifyOutcome,
    ) {
        let status = if outcome.success {
            ActivityStatus::Success
        } else {
            ActivityStatus::Error
        };
        let summary = format!("{}/{} {}", iteration, max_iterations, outcome.summary());
        let detail = format!(
            "{}/{} {}: {}",
            iteration,
            max_iterations,
            command,
            outcome.summary()
        );
        let now = Instant::now();

        self.checks.push(CheckActivity {
            tool_use_id: None,
            command: command.to_string(),
            status,
            summary,
            started_at: now,
            finished_at: Some(now),
        });
        trim_vec_front(&mut self.checks, Self::MAX_CHECKS);

        if !outcome.success {
            self.last_error = Some(detail.clone());
        }
        self.record_info_with_status("Verify", &detail, status);
    }

    pub(crate) fn record_worktree_changed(&mut self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }

        for path in paths.iter().take(Self::MAX_FILES) {
            self.upsert_file_activity(
                FileActivity {
                    tool_use_id: None,
                    path: path.clone(),
                    action: FileAction::Modify,
                    count: 1,
                    last_status: ActivityStatus::Success,
                    lines_added: 0,
                    lines_removed: 0,
                    preview: None,
                    detail: Some("changed outside native file tools".to_string()),
                },
                ActivityStatus::Success,
            );
        }

        let detail = if paths.len() == 1 {
            format!("external file change: {}", paths[0])
        } else {
            format!("external file changes: {} files", paths.len())
        };
        self.record_info_with_status("Files", &detail, ActivityStatus::Success);
    }

    fn record_info_with_status(&mut self, label: &str, detail: &str, status: ActivityStatus) {
        let id = self.next_id();
        self.activity_items.push(ActivityItem::info(
            id,
            label.to_string(),
            detail.to_string(),
        ));
        if let Some(item) = self.activity_items.last_mut() {
            item.status = status;
        }
        self.trim_activity();
    }

    pub(crate) fn record_permission_requested(&mut self, tool_name: &str, input_summary: &str) {
        self.record_info(
            "Permission",
            &format!("requested for {tool_name}: {input_summary}"),
        );
    }

    pub(crate) fn record_permission_answered(&mut self, tool_name: &str, answer: &str) {
        self.record_info("Permission", &format!("{answer} for {tool_name}"));
    }

    pub(crate) fn record_response_metrics(&mut self, detail: &str) {
        let id = self.next_id();
        self.activity_items.push(ActivityItem::info(
            id,
            "Response".to_string(),
            detail.to_string(),
        ));
        if let Some(item) = self.activity_items.last_mut() {
            item.status = ActivityStatus::Success;
        }
        self.trim_activity();
    }

    pub(crate) fn interrupt_active(&mut self, reason: &str) {
        for item in &mut self.activity_items {
            if item.status == ActivityStatus::Running {
                item.finish(ActivityStatus::Interrupted, reason.to_string());
            }
        }
        self.active_activity_id = None;
        for check in &mut self.checks {
            if check.status == ActivityStatus::Running {
                check.status = ActivityStatus::Interrupted;
                check.summary = reason.to_string();
                check.finished_at = Some(Instant::now());
            }
        }
        for file in &mut self.file_activity {
            if file.last_status == ActivityStatus::Running {
                file.last_status = ActivityStatus::Interrupted;
            }
        }
        for graph in &mut self.graph_activity {
            if graph.status == ActivityStatus::Running {
                graph.status = ActivityStatus::Interrupted;
            }
        }
    }

    pub(crate) fn finish_turn(
        &mut self,
        tool_counts: &[(String, u32)],
        elapsed: Option<Duration>,
        tokens: u32,
    ) {
        for item in &mut self.activity_items {
            if item.status == ActivityStatus::Running {
                item.finish(ActivityStatus::Success, item.detail.clone());
            }
        }
        for graph in &mut self.graph_activity {
            if graph.status == ActivityStatus::Running {
                graph.status = ActivityStatus::Success;
            }
        }
        self.active_activity_id = None;
        let checks_failed = self
            .checks
            .iter()
            .filter(|check| {
                check.status == ActivityStatus::Error
                    && self
                        .turn_started_at
                        .map(|started_at| check.started_at >= started_at)
                        .unwrap_or(true)
            })
            .count() as u32;
        if !tool_counts.is_empty() || tokens > 0 {
            let file_summary = summarize_files(&self.file_activity);
            self.completed_turns.push(TurnSummary {
                label: turn_label(tool_counts),
                file_summary,
                elapsed,
                tokens,
                checks_failed,
            });
            trim_vec_front(&mut self.completed_turns, Self::MAX_TURNS);
        }
        self.turn_started_at = None;
        trim_vec_front(&mut self.file_activity, Self::MAX_FILES);
    }

    pub(crate) fn next_tab(&mut self) {
        self.active_tab = self.active_tab.next();
        self.side_panel_scroll = 0;
    }

    pub(crate) fn previous_tab(&mut self) {
        self.active_tab = self.active_tab.previous();
        self.side_panel_scroll = 0;
    }

    pub(crate) fn set_tab(&mut self, tab: SidePanelTab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.side_panel_scroll = 0;
        }
    }

    pub(crate) fn scroll_side_panel_down(&mut self, amount: u16) {
        let cap = self.side_panel_scroll_cap();
        self.side_panel_scroll = self.side_panel_scroll.saturating_add(amount).min(cap);
    }

    pub(crate) fn scroll_side_panel_up(&mut self, amount: u16) {
        self.side_panel_scroll = self.side_panel_scroll.saturating_sub(amount);
    }

    /// Jump the side-panel scroll to an absolute position, clamped to the
    /// per-tab cap. Used by mouse drags on the scrollbar thumb so a click at
    /// the bottom of the track lands at the bottom of the content.
    pub(crate) fn set_side_panel_scroll(&mut self, value: u16) {
        let cap = self.side_panel_scroll_cap();
        self.side_panel_scroll = value.min(cap);
    }

    fn side_panel_scroll_cap(&self) -> u16 {
        let line_count = match self.active_tab {
            SidePanelTab::Activity => {
                let current = 2;
                let error = if self.last_error.is_some() { 3 } else { 0 };
                let files = if self.file_activity.is_empty() {
                    3
                } else {
                    3 + self
                        .file_activity
                        .iter()
                        .rev()
                        .take(Self::ACTIVITY_FILE_PREVIEW_ROWS)
                        .map(|file| if file.preview.is_some() { 2 } else { 1 })
                        .sum::<usize>()
                };
                let checks = if self.checks.is_empty() {
                    3
                } else {
                    3 + self.checks.len().min(Self::ACTIVITY_CHECK_PREVIEW_ROWS)
                };
                let timeline = 2 + self.activity_items.len().max(1);
                let turns = 2 + self.completed_turns.len().clamp(1, 4);
                current + error + files + checks + timeline + turns
            }
            SidePanelTab::Files => {
                if self.file_activity.is_empty() {
                    2
                } else {
                    let file_rows = self
                        .file_activity
                        .iter()
                        .rev()
                        .take(24)
                        .map(|file| if file.preview.is_some() { 2 } else { 1 })
                        .sum::<usize>();
                    3 + file_rows
                }
            }
            SidePanelTab::Checks => {
                if self.checks.is_empty() {
                    4
                } else {
                    3 + self.checks.len().min(16)
                }
            }
            SidePanelTab::Context => 16 + self.graph_activity.len().min(4),
        };
        line_count.saturating_sub(1).min(u16::MAX as usize) as u16
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_activity_id;
        self.next_activity_id = self.next_activity_id.saturating_add(1);
        id
    }

    fn trim_activity(&mut self) {
        trim_vec_front(&mut self.activity_items, Self::MAX_ACTIVITY);
        self.refresh_active_activity();
    }

    fn refresh_active_activity(&mut self) {
        self.active_activity_id = self
            .activity_items
            .iter()
            .rev()
            .find(|item| item.status == ActivityStatus::Running)
            .map(|item| item.id);
    }

    fn match_running_activity(
        &mut self,
        tool_use_id: Option<&str>,
        tool_name: &str,
        input_fingerprint: Option<&str>,
    ) -> Option<&mut ActivityItem> {
        if let Some(tool_use_id) = tool_use_id
            && let Some(idx) = self.activity_items.iter().position(|item| {
                item.status == ActivityStatus::Running
                    && item.tool_use_id.as_deref() == Some(tool_use_id)
            })
        {
            return self.activity_items.get_mut(idx);
        }
        if let Some(input_fingerprint) = input_fingerprint
            && let Some(idx) = self.activity_items.iter().position(|item| {
                item.label == tool_name
                    && item.status == ActivityStatus::Running
                    && item.input_fingerprint.as_deref() == Some(input_fingerprint)
            })
        {
            return self.activity_items.get_mut(idx);
        }
        self.activity_items
            .iter_mut()
            .find(|item| item.label == tool_name && item.status == ActivityStatus::Running)
    }

    fn running_file_for_result(
        &mut self,
        tool_use_id: Option<&str>,
        tool_name: &str,
        input: Option<&serde_json::Value>,
    ) -> Option<&mut FileActivity> {
        if let Some(tool_use_id) = tool_use_id
            && let Some(idx) = self.file_activity.iter().rposition(|file| {
                file.last_status == ActivityStatus::Running
                    && file.tool_use_id.as_deref() == Some(tool_use_id)
            })
        {
            return self.file_activity.get_mut(idx);
        }
        if let Some(file_match) = input.and_then(|input| file_activity_from_tool(tool_name, input))
            && let Some(idx) = self.file_activity.iter().rposition(|file| {
                file.last_status == ActivityStatus::Running
                    && file.path == file_match.path
                    && file.action == file_match.action
            })
        {
            return self.file_activity.get_mut(idx);
        }
        self.file_activity
            .iter_mut()
            .rev()
            .find(|file| file.last_status == ActivityStatus::Running)
    }

    fn upsert_file_activity(&mut self, mut file: FileActivity, status: ActivityStatus) {
        if let Some(existing) = self
            .file_activity
            .iter_mut()
            .find(|existing| existing.path == file.path && existing.action == file.action)
        {
            existing.count = existing.count.saturating_add(1);
            existing.last_status = status;
            existing.lines_added = existing.lines_added.saturating_add(file.lines_added);
            existing.lines_removed = existing.lines_removed.saturating_add(file.lines_removed);
            if file.preview.is_some() {
                existing.preview = file.preview.take();
            }
            if file.detail.is_some() {
                existing.detail = file.detail.take();
            }
            return;
        }
        file.last_status = status;
        self.file_activity.push(file);
        trim_vec_front(&mut self.file_activity, Self::MAX_FILES);
    }
}
