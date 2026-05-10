//! Per-row widgets used by the side-panel tabs.
//!
//! Each function returns a single ratatui `Line` (or pushes one onto a
//! caller-owned vector). They handle styling and width clamping so the tab
//! bodies in `tabs.rs` can stay declarative.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    ActivityStatus, App, CheckActivity, FileActivity, TurnSummary, clr, format_elapsed,
    workspace::FileAction,
};

use super::i18n::ws_t;
use super::status::status_style;
use super::text::{fit_text, pad_right, truncate_command, truncate_left};

pub(super) fn push_header(lines: &mut Vec<Line<'static>>, text: &str) {
    lines.push(Line::from(Span::styled(
        text.to_string(),
        Style::default()
            .fg(clr().accent)
            .add_modifier(Modifier::BOLD),
    )));
}

#[cfg(test)]
mod response_metric_snapshot_tests {
    use super::*;

    fn line_snapshot(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>()
    }

    fn lines_snapshot(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(line_snapshot)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn response_metric_timeline_row_snapshot() {
        let line = timeline_item_line(
            ActivityStatus::Success,
            "Response",
            "openai/gpt-test | total 2.0s | first 300ms | 25.0 tok/s | 55 tok",
            None,
            0,
            96,
        );
        let text = line_snapshot(&line);

        assert!(text.contains("OK"));
        assert!(text.contains("Response"));
        assert!(text.contains("25.0 tok/s"));
        assert!(text.contains("55 tok"));
    }

    #[test]
    fn golden_activity_running_tool_row() {
        let line = activity_item_line(
            ActivityStatus::Running,
            "Bash",
            "cargo test",
            Some(std::time::Duration::from_secs(2)),
            80,
        );

        assert_eq!(line_snapshot(&line), "RUN Bash cargo test 2.0s");
    }

    #[test]
    fn golden_permission_attention_row() {
        let line = warning_line("permission required: Write", 80);

        assert_eq!(line_snapshot(&line), " ⚠  permission required: Write");
    }

    #[test]
    fn golden_cli_safety_boundary_row() {
        let line = warning_line(
            "CLI boundary: external CLI owns internal tools; code-cli preflights edits",
            96,
        );

        assert_eq!(
            line_snapshot(&line),
            " ⚠  CLI boundary: external CLI owns internal tools; code-cli preflights edits"
        );
    }

    #[test]
    fn golden_needs_attention_permission_block() {
        let lines = vec![
            warning_line("permission required: Write", 80),
            dim_line("write C:/repo/src/lib.rs", 80),
            dim_line("y allow | a always | n deny", 80),
        ];

        assert_eq!(
            lines_snapshot(&lines),
            " \u{26A0}  permission required: Write\nwrite C:/repo/src/lib.rs\ny allow | a always | n deny"
        );
    }
}

pub(super) fn alert_line(text: &str, width: usize) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            " ERR ",
            Style::default()
                .fg(Color::Rgb(255, 220, 220))
                .bg(Color::Rgb(104, 35, 47))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {}", fit_text(text, width.saturating_sub(6))),
            Style::default().fg(clr().error),
        ),
    ])
}

pub(super) fn dim_line(text: &str, width: usize) -> Line<'static> {
    Line::from(Span::styled(
        fit_text(text, width),
        Style::default().fg(clr().dim),
    ))
}

pub(super) fn warning_line(text: &str, width: usize) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            " \u{26A0} ",
            Style::default()
                .fg(Color::Rgb(255, 230, 160))
                .bg(Color::Rgb(96, 70, 24))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {}", fit_text(text, width.saturating_sub(4))),
            Style::default().fg(Color::Rgb(220, 180, 80)),
        ),
    ])
}

pub(super) fn pair_line(label: &str, value: &str, width: usize) -> Line<'static> {
    let label_width = UnicodeWidthStr::width(label).max(8);
    let available = width.saturating_sub(label_width + 1);
    let label = pad_right(label, label_width);
    Line::from(vec![
        Span::styled(format!("{label} "), Style::default().fg(clr().dim)),
        Span::styled(fit_text(value, available), Style::default().fg(clr().text)),
    ])
}

/// Same layout as `pair_line` but renders the value in `value_color` and
/// bold. Used for status rows where the value itself carries a severity
/// signal (e.g. context health: OK / WARN / HIGH / CRITICAL).
pub(super) fn pair_status_line(
    label: &str,
    value: &str,
    value_color: Color,
    width: usize,
) -> Line<'static> {
    let label_width = UnicodeWidthStr::width(label).max(8);
    let available = width.saturating_sub(label_width + 1);
    let label = pad_right(label, label_width);
    Line::from(vec![
        Span::styled(format!("{label} "), Style::default().fg(clr().dim)),
        Span::styled(
            fit_text(value, available),
            Style::default()
                .fg(value_color)
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

pub(super) fn activity_item_line(
    status: ActivityStatus,
    label: &str,
    detail: &str,
    elapsed: Option<std::time::Duration>,
    width: usize,
) -> Line<'static> {
    let elapsed = elapsed.map(format_elapsed).unwrap_or_default();
    let mut text = if elapsed.is_empty() {
        format!("{label} {detail}")
    } else {
        format!("{label} {detail} {elapsed}")
    };
    text = fit_text(&text, width.saturating_sub(5));
    Line::from(vec![
        Span::styled(format!("{:<4}", status.label()), status_style(status)),
        Span::styled(text, Style::default().fg(clr().text)),
    ])
}

pub(super) fn timeline_item_line(
    status: ActivityStatus,
    label: &str,
    detail: &str,
    elapsed: Option<std::time::Duration>,
    idx: usize,
    width: usize,
) -> Line<'static> {
    let elapsed = elapsed.map(format_elapsed).unwrap_or_default();
    let marker = if idx == 0 { "\u{25CF}" } else { "\u{2502}" };
    let suffix = if elapsed.is_empty() {
        String::new()
    } else {
        format!(" {}", elapsed)
    };
    let text = fit_text(
        &format!("{} {}{}", label, detail, suffix),
        width.saturating_sub(7),
    );
    Line::from(vec![
        Span::styled(format!(" {} ", marker), status_style(status)),
        Span::styled(format!("{:<3}", status.label()), status_style(status)),
        Span::styled(text, Style::default().fg(clr().text)),
    ])
}

pub(super) fn file_line(file: &FileActivity, width: usize) -> Line<'static> {
    let count = if file.count > 1 {
        format!(" x{}", file.count)
    } else {
        String::new()
    };
    let label = file.action.label();
    let delta = file_delta(file);
    let label_width = label
        .len()
        .saturating_add(6)
        .saturating_add(count.len())
        .saturating_add(delta.len());
    let path = truncate_left(&file.path, width.saturating_sub(label_width));
    Line::from(vec![
        Span::styled(format!("{label:<7}"), Style::default().fg(clr().accent)),
        Span::styled(
            format!("{:<4}", file.last_status.label()),
            status_style(file.last_status),
        ),
        Span::styled(path, Style::default().fg(clr().text)),
        Span::styled(delta, Style::default().fg(clr().dim)),
        Span::styled(count, Style::default().fg(clr().dim)),
    ])
}

fn file_delta(file: &FileActivity) -> String {
    match (file.lines_added, file.lines_removed) {
        (0, 0) => String::new(),
        (added, 0) => format!(" +{added}"),
        (0, removed) => format!(" -{removed}"),
        (added, removed) => format!(" +{added}/-{removed}"),
    }
}

pub(super) fn file_summary_line(app: &App, width: usize) -> Line<'static> {
    let created = file_count_with_action(app, FileAction::Create);
    let modified = file_count_with_action(app, FileAction::Modify);
    let read = file_count_with_action(app, FileAction::Read);
    let added: usize = app
        .workspace
        .file_activity
        .iter()
        .map(|f| f.lines_added)
        .sum();
    let removed: usize = app
        .workspace
        .file_activity
        .iter()
        .map(|f| f.lines_removed)
        .sum();
    let text = format!(
        "{} {}  {} {}  {} {}  +{} -{}",
        ws_t(app, "create"),
        created,
        ws_t(app, "modify"),
        modified,
        ws_t(app, "read"),
        read,
        added,
        removed
    );
    Line::from(Span::styled(
        fit_text(&text, width),
        Style::default().fg(clr().dim),
    ))
}

fn file_count_with_action(app: &App, action: FileAction) -> usize {
    app.workspace
        .file_activity
        .iter()
        .filter(|file| file.action == action)
        .count()
}

pub(super) fn check_line(check: &CheckActivity, width: usize) -> Line<'static> {
    let elapsed = format_elapsed(check.elapsed());
    let summary = if check.summary.is_empty() {
        elapsed
    } else {
        format!("{} {}", elapsed, check.summary)
    };
    let text = format!(
        "{} {}",
        truncate_command(&check.command, width.saturating_sub(9)),
        summary
    );
    Line::from(vec![
        Span::styled(
            format!("{:<4}", check.status.label()),
            status_style(check.status),
        ),
        Span::styled(
            fit_text(&text, width.saturating_sub(5)),
            Style::default().fg(clr().text),
        ),
    ])
}

pub(super) fn check_summary_line(app: &App, width: usize) -> Line<'static> {
    let running = check_count(app, ActivityStatus::Running);
    let passed = check_count(app, ActivityStatus::Success);
    let failed = check_count(app, ActivityStatus::Error);
    let text = format!(
        "{} {}  {} {}  {} {}",
        ws_t(app, "running_short"),
        running,
        ws_t(app, "passed"),
        passed,
        ws_t(app, "failed"),
        failed
    );
    let status = rollup_status(failed, running);
    Line::from(vec![
        Span::styled(format!("{:<4}", status.label()), status_style(status)),
        Span::styled(
            fit_text(&text, width.saturating_sub(5)),
            Style::default().fg(clr().dim),
        ),
    ])
}

fn check_count(app: &App, status: ActivityStatus) -> usize {
    app.workspace
        .checks
        .iter()
        .filter(|check| check.status == status)
        .count()
}

fn rollup_status(failed: usize, running: usize) -> ActivityStatus {
    if failed > 0 {
        ActivityStatus::Error
    } else if running > 0 {
        ActivityStatus::Running
    } else {
        ActivityStatus::Success
    }
}

pub(super) fn turn_line(app: &App, turn: &TurnSummary, width: usize) -> Line<'static> {
    let elapsed = turn.elapsed.map(format_elapsed).unwrap_or_default();
    let mut suffix = if elapsed.is_empty() {
        format!("{} {}", turn.tokens, ws_t(app, "tok"))
    } else {
        format!("{} {} {}", turn.tokens, ws_t(app, "tok"), elapsed)
    };
    if turn.checks_failed > 0 {
        suffix.push_str(&format!(" {} {}", turn.checks_failed, ws_t(app, "failed")));
    }
    if !turn.file_summary.is_empty() {
        suffix.push_str(&format!(" {}", turn.file_summary));
    }
    Line::from(Span::styled(
        fit_text(&format!("{} {}", turn.label, suffix), width),
        Style::default().fg(clr().dim),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_line_uses_display_width_for_korean_labels() {
        let line = pair_line("공급자", "openai/api", 18);

        assert!(line.width() <= 18);
    }
}
