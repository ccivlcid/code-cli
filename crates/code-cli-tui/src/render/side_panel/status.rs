//! Workspace health, operation mode, and the compact status line above tabs.
//!
//! `WorkspaceHealth` is the single source of truth for the overall panel
//! state — it drives both the border color and the status row. The
//! `*_display` helpers translate raw config values into user-facing labels.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{ActivityStatus, App, clr};

use super::i18n::ws_t;
use super::text::fit_text;

pub(super) struct WorkspaceHealth {
    pub(super) status: ActivityStatus,
    pub(super) title: &'static str,
    pub(super) detail: String,
}

#[derive(Clone, Copy)]
struct WorkspaceCounters {
    files: usize,
    checks: usize,
    running: usize,
    failed: usize,
}

#[derive(Clone, Copy)]
struct CounterLabels<'a> {
    files: &'a str,
    checks: &'a str,
    running: &'a str,
    failed: &'a str,
}

pub(super) fn workspace_health(app: &App) -> WorkspaceHealth {
    if let Some(error) = &app.workspace.last_error {
        return WorkspaceHealth {
            status: ActivityStatus::Error,
            title: ws_t(app, "needs_attention"),
            detail: error.clone(),
        };
    }
    if let Some(item) = app
        .workspace
        .activity_items
        .iter()
        .rev()
        .find(|item| item.status == ActivityStatus::Running)
    {
        return WorkspaceHealth {
            status: ActivityStatus::Running,
            title: ws_t(app, "running_title"),
            detail: format!("{} {}", item.label, item.detail),
        };
    }
    if app.is_streaming {
        return WorkspaceHealth {
            status: ActivityStatus::Running,
            title: ws_t(app, "responding"),
            detail: ws_t(app, "waiting_model").to_string(),
        };
    }
    WorkspaceHealth {
        status: ActivityStatus::Success,
        title: ws_t(app, "ready"),
        detail: ws_t(app, "idle").to_string(),
    }
}

pub(super) fn compact_status_line(
    app: &App,
    health: &WorkspaceHealth,
    width: usize,
) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }
    if width < 8 {
        return Line::from(Span::styled(
            fit_text(health.status.label(), width),
            status_style(health.status).add_modifier(Modifier::BOLD),
        ));
    }
    let (mode_label, _, mode_status) = operation_mode(app);
    let (mode_text, counters) = compact_tail(app, mode_label, width);
    let tail_width = UnicodeWidthStr::width(mode_text.as_str())
        .saturating_add(UnicodeWidthStr::width(counters.as_str()));
    let label_width = width.saturating_sub(6 + tail_width);
    let label = fit_text(&format!("{} {}", health.title, health.detail), label_width);
    Line::from(vec![
        Span::styled(
            format!(" {:<4} ", health.status.label()),
            status_style(health.status).add_modifier(Modifier::BOLD),
        ),
        Span::styled(label, Style::default().fg(clr().text)),
        Span::styled(
            mode_text,
            status_style(mode_status).add_modifier(Modifier::BOLD),
        ),
        Span::styled(counters, Style::default().fg(clr().dim)),
    ])
}

fn compact_tail(app: &App, mode: &str, width: usize) -> (String, String) {
    let mode_text = if width >= 26 {
        format!(" {mode}")
    } else {
        String::new()
    };
    let counters = if width >= 32 {
        counter_tail(app, WorkspaceCounters::from_app(app), width, &mode_text)
    } else {
        String::new()
    };
    (mode_text, counters)
}

impl WorkspaceCounters {
    fn from_app(app: &App) -> Self {
        let running = app
            .workspace
            .activity_items
            .iter()
            .filter(|item| item.status == ActivityStatus::Running)
            .count();
        let failed = app
            .workspace
            .checks
            .iter()
            .filter(|check| check.status == ActivityStatus::Error)
            .count();
        Self {
            files: app.workspace.file_activity.len(),
            checks: app.workspace.checks.len(),
            running,
            failed,
        }
    }
}

fn counter_tail(app: &App, counters: WorkspaceCounters, width: usize, mode_text: &str) -> String {
    let mode_width = UnicodeWidthStr::width(mode_text);
    let budget = width.saturating_sub(10 + mode_width);
    counter_tail_for_budget(counter_labels(app), counters, budget)
}

fn counter_labels(app: &App) -> CounterLabels<'_> {
    CounterLabels {
        files: ws_t(app, "files"),
        checks: ws_t(app, "checks"),
        running: ws_t(app, "running_short"),
        failed: ws_t(app, "failed"),
    }
}

fn counter_tail_for_budget(
    labels: CounterLabels<'_>,
    counters: WorkspaceCounters,
    budget: usize,
) -> String {
    let candidates = counter_candidates(labels, counters);
    candidates
        .into_iter()
        .find(|text| UnicodeWidthStr::width(text.as_str()) <= budget)
        .unwrap_or_default()
}

fn counter_candidates(labels: CounterLabels<'_>, counters: WorkspaceCounters) -> [String; 4] {
    [
        format!(
            " {} {} {} {} {} {} {} {}",
            labels.files,
            counters.files,
            labels.checks,
            counters.checks,
            labels.running,
            counters.running,
            labels.failed,
            counters.failed
        ),
        format!(
            " {} {} {} {} {} {}",
            labels.files,
            counters.files,
            labels.checks,
            counters.checks,
            labels.failed,
            counters.failed
        ),
        format!(
            " {} {} {} {}",
            labels.files, counters.files, labels.checks, counters.checks
        ),
        format!(" {} {}", labels.files, counters.files),
    ]
}

pub(super) fn operation_mode(app: &App) -> (&'static str, &'static str, ActivityStatus) {
    let bg_label = app.bg_tasks.general_label.to_ascii_lowercase();
    if bg_label.contains("plan consensus") {
        return (
            "PLAN",
            "read-only consensus agents",
            ActivityStatus::Running,
        );
    }
    if bg_label.contains("debug consensus") {
        return (
            "DEBUG",
            "read-only diagnostic agents",
            ActivityStatus::Running,
        );
    }
    if is_subagent_active(app) {
        return (
            "SUBAGENT",
            ws_t(app, "subagent_detail"),
            ActivityStatus::Running,
        );
    }
    let mode = app
        .engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode)
        .unwrap_or(code_cli_tools::PermissionMode::Default);
    match mode {
        code_cli_tools::PermissionMode::Plan => {
            ("PLAN", ws_t(app, "plan_detail"), ActivityStatus::Info)
        }
        code_cli_tools::PermissionMode::Bypass => {
            ("TRUST", trust_detail(app), ActivityStatus::Running)
        }
        code_cli_tools::PermissionMode::AcceptEdits => {
            ("EDITS", file_edits_detail(app), ActivityStatus::Success)
        }
        code_cli_tools::PermissionMode::Default => (
            "MANUAL",
            ws_t(app, "manual_detail"),
            ActivityStatus::Success,
        ),
    }
}

fn is_subagent_active(app: &App) -> bool {
    let bg_label = app.bg_tasks.general_label.to_ascii_lowercase();
    bg_label.contains("swarm")
        || bg_label.contains("consensus")
        || app
            .workspace
            .activity_items
            .iter()
            .rev()
            .take(6)
            .any(|item| item.label.eq_ignore_ascii_case("agent"))
}

pub(super) fn status_style(status: ActivityStatus) -> Style {
    let color = match status {
        ActivityStatus::Running => clr().accent,
        ActivityStatus::Success => clr().success,
        ActivityStatus::Error => clr().error,
        ActivityStatus::Interrupted => clr().dim,
        ActivityStatus::Info => clr().dim,
    };
    let style = Style::default().fg(color);
    if status.is_terminal() {
        style
    } else {
        style.add_modifier(Modifier::BOLD)
    }
}

pub(super) fn model_display(app: &App) -> &str {
    if app.engine.model.is_empty() {
        "default"
    } else {
        app.engine.model.as_str()
    }
}

pub(super) fn provider_display(app: &App) -> String {
    let badge = provider_runtime_badge(app);
    let provider = if app.provider_name == "openai" && app.provider_mode == "cli" {
        "openai/codex"
    } else if app.provider_name == "openai" {
        "openai/api"
    } else if app.provider_name == "gemini" && app.provider_mode == "cli" {
        "gemini/cli"
    } else {
        match app.provider_name.as_str() {
            "anthropic" => "anthropic",
            "gemini" => "gemini",
            "cursor" => "cursor",
            "custom" => "custom",
            _ => "provider",
        }
    };
    format!("{badge} {provider}")
}

fn provider_runtime_badge(app: &App) -> &'static str {
    if app.provider_mode == "cli" {
        code_cli_provider::ProviderCapabilities::wrap_cli().badge()
    } else if app.provider_name == "custom" {
        code_cli_provider::ProviderCapabilities::custom_api().badge()
    } else {
        code_cli_provider::ProviderCapabilities::native_api(&app.provider_name).badge()
    }
}

pub(super) fn permission_mode(app: &App) -> &'static str {
    let mode = app
        .engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode)
        .unwrap_or(code_cli_tools::PermissionMode::Default);
    match mode {
        code_cli_tools::PermissionMode::Bypass => trust_label(app),
        code_cli_tools::PermissionMode::AcceptEdits => file_edits_label(app),
        code_cli_tools::PermissionMode::Plan => ws_t(app, "plan"),
        code_cli_tools::PermissionMode::Default => ws_t(app, "manual"),
    }
}

fn trust_label(app: &App) -> &'static str {
    if app.lang() == "ko" {
        "전체 신뢰"
    } else {
        "trust all"
    }
}

fn file_edits_label(app: &App) -> &'static str {
    if app.lang() == "ko" {
        "파일 편집"
    } else {
        "file edits"
    }
}

fn trust_detail(app: &App) -> &'static str {
    if app.lang() == "ko" {
        "모든 도구 실행 허용"
    } else {
        "all tool actions allowed"
    }
}

fn file_edits_detail(app: &App) -> &'static str {
    if app.lang() == "ko" {
        "파일 편집 허용, Bash는 확인"
    } else {
        "file edits allowed, Bash still asks"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> CounterLabels<'static> {
        CounterLabels {
            files: "files",
            checks: "checks",
            running: "running",
            failed: "failed",
        }
    }

    fn counters() -> WorkspaceCounters {
        WorkspaceCounters {
            files: 2,
            checks: 1,
            running: 0,
            failed: 1,
        }
    }

    #[test]
    fn counter_tail_uses_readable_labels() {
        let text = counter_tail_for_budget(labels(), counters(), 80);

        assert_eq!(text, " files 2 checks 1 running 0 failed 1");
        assert!(!text.contains("F2"));
        assert!(!text.contains("C1"));
        assert!(!text.contains("!1"));
    }

    #[test]
    fn counter_tail_drops_lower_priority_labels_when_narrow() {
        assert_eq!(
            counter_tail_for_budget(labels(), counters(), 20),
            " files 2 checks 1"
        );
        assert_eq!(counter_tail_for_budget(labels(), counters(), 8), " files 2");
        assert_eq!(counter_tail_for_budget(labels(), counters(), 7), "");
    }
}
