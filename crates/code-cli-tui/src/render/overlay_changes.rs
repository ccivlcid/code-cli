//! `/changes` overlay — list of journal entries plus a per-entry unified diff.
//!
//! Two modes share the same overlay rect:
//! - List: one row per Edit/Write, newest at the bottom.
//! - Detail: unified diff for the selected entry.
//!
//! Diff rendering uses `similar::TextDiff` directly rather than going through
//! `overlay_diff` because the permission overlay caps at 30 lines; the
//! `/changes` viewer wants the full diff (with scrolling).

use crate::{App, ChangeRecord, ChangesViewerMode, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use similar::{ChangeTag, TextDiff};
use unicode_width::UnicodeWidthChar;

use super::overlay_shared::{centered_rect, fit_line};

pub(crate) fn render_changes_viewer(f: &mut Frame, app: &App, messages_area: Rect) {
    let viewer = match &app.overlays.changes_viewer {
        Some(v) => v,
        None => return,
    };

    let width = messages_area
        .width
        .saturating_sub(2)
        .min(110)
        .max(messages_area.width.min(20));
    let height = messages_area
        .height
        .saturating_sub(1)
        .min(28)
        .max(messages_area.height.min(8));
    if width == 0 || height == 0 {
        return;
    }
    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);

    let bg = Color::Rgb(22, 24, 28);
    let border = clr().tool;
    let total = viewer.records.len();
    let title = match viewer.mode {
        ChangesViewerMode::List => {
            fit_line(&format!(" AI Changes ({} entries) ", total), width as usize)
        }
        ChangesViewerMode::Detail => {
            let path = viewer
                .records
                .get(viewer.selected)
                .map(|r| r.path.as_str())
                .unwrap_or("?");
            fit_line(
                &format!(
                    " Diff: {} ({}/{}) ",
                    path,
                    viewer.selected + 1,
                    total.max(1)
                ),
                width as usize,
            )
        }
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border).bg(bg))
        .title(Span::styled(
            title,
            Style::default().fg(border).add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);

    let inner = block.inner(area);
    f.render_widget(block.style(Style::default().bg(bg)), area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    match viewer.mode {
        ChangesViewerMode::List => render_list(f, viewer, chunks[0], bg),
        ChangesViewerMode::Detail => render_detail(f, viewer, chunks[0], bg),
    }
    render_footer(f, viewer.mode, chunks[1], bg);
}

fn render_list(f: &mut Frame, viewer: &crate::ChangesViewer, area: Rect, bg: Color) {
    let max_w = area.width as usize;
    let visible_rows = area.height as usize;
    let total = viewer.records.len();

    let start = if visible_rows >= total {
        0
    } else {
        let half = visible_rows / 2;
        viewer
            .selected
            .saturating_sub(half)
            .min(total.saturating_sub(visible_rows))
    };
    let end = (start + visible_rows).min(total);

    let mut lines = Vec::with_capacity(end - start);
    for idx in start..end {
        let record = &viewer.records[idx];
        let selected = idx == viewer.selected;
        let row = format_list_row(record, max_w);
        let style = list_row_style(record, selected, bg);
        lines.push(Line::from(Span::styled(row, style)));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(bg)), area);
}

fn format_list_row(record: &ChangeRecord, max_w: usize) -> String {
    let op = match record.op.as_str() {
        "write" => "WRITE",
        "edit" => "EDIT ",
        "external" => "EXT  ",
        "delete" => "DEL  ",
        other => {
            // Fall back to the raw op upper-cased so unexpected entries are
            // still visible rather than silently mis-labeled.
            return fit_line(
                &format!("{:>5} {}", other.to_uppercase(), record.path),
                max_w,
            );
        }
    };
    let delta = if record.before.is_none() {
        format!("+{}", record.added)
    } else {
        format!("+{} -{}", record.added, record.removed)
    };
    let when = relative_time(record.ts);
    let raw = format!("  {} {} {}  ({})", op, when, record.path, delta);
    fit_line(&raw, max_w)
}

fn relative_time(ts: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(ts);
    if ts == 0 || ts > now {
        return "         ".to_string();
    }
    let elapsed = now - ts;
    if elapsed < 60 {
        format!("{:>4}s ago", elapsed)
    } else if elapsed < 3600 {
        format!("{:>4}m ago", elapsed / 60)
    } else if elapsed < 86400 {
        format!("{:>4}h ago", elapsed / 3600)
    } else {
        format!("{:>4}d ago", elapsed / 86400)
    }
}

fn list_row_style(record: &ChangeRecord, selected: bool, bg: Color) -> Style {
    let fg = if record.before.is_none() {
        clr().success
    } else {
        clr().text
    };
    if selected {
        Style::default()
            .fg(fg)
            .bg(clr().tool)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(fg).bg(bg)
    }
}

fn render_detail(f: &mut Frame, viewer: &crate::ChangesViewer, area: Rect, bg: Color) {
    let Some(record) = viewer.records.get(viewer.selected) else {
        return;
    };
    let max_w = area.width as usize;
    let lines = build_diff_lines(record, max_w, bg);
    let visible = area.height as usize;
    let total = lines.len();
    let scroll = (viewer.scroll as usize).min(total.saturating_sub(visible.max(1)));
    let end = (scroll + visible).min(total);
    let slice: Vec<Line<'static>> = lines[scroll..end].to_vec();
    f.render_widget(Paragraph::new(slice).style(Style::default().bg(bg)), area);
}

fn build_diff_lines(record: &ChangeRecord, width: usize, bg: Color) -> Vec<Line<'static>> {
    let max_w = width.saturating_sub(2);
    let prefix_w = 2;
    let body_w = max_w.saturating_sub(prefix_w);

    let before = record.before.as_deref().unwrap_or("");
    let after = record.after.as_str();

    if record.before.is_none() {
        // Pure creation: render as all-green.
        return after
            .lines()
            .map(|line| {
                let body = truncate_to_width(line, body_w);
                Line::from(Span::styled(
                    format!("+ {}", body),
                    Style::default().fg(clr().success).bg(bg),
                ))
            })
            .collect();
    }

    let diff = TextDiff::from_lines(before, after);
    diff.iter_all_changes()
        .map(|change| {
            let raw: &str = change.value();
            let trimmed = raw.strip_suffix('\n').unwrap_or(raw);
            let (prefix, fg) = match change.tag() {
                ChangeTag::Delete => ("- ", clr().error),
                ChangeTag::Insert => ("+ ", clr().success),
                ChangeTag::Equal => ("  ", clr().dim),
            };
            let body = truncate_to_width(trimmed, body_w);
            Line::from(Span::styled(
                format!("{}{}", prefix, body),
                Style::default().fg(fg).bg(bg),
            ))
        })
        .collect()
}

fn truncate_to_width(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let mut total = 0usize;
    for ch in text.chars() {
        total += UnicodeWidthChar::width(ch).unwrap_or(0);
        if total > max_width {
            break;
        }
    }
    if total <= max_width {
        return text.to_string();
    }
    if max_width <= 1 {
        return "\u{2026}".to_string();
    }
    let mut out = String::new();
    let mut used = 1;
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > max_width {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('\u{2026}');
    out
}

fn render_footer(f: &mut Frame, mode: ChangesViewerMode, area: Rect, bg: Color) {
    let hint = match mode {
        ChangesViewerMode::List => " ↑/↓ select   Enter view diff   Esc/q close ",
        ChangesViewerMode::Detail => " ↑/↓ scroll   ←/→ prev/next file   Esc/q back ",
    };
    let line = Line::from(Span::styled(
        fit_line(hint, area.width as usize),
        Style::default().fg(clr().dim).bg(bg),
    ));
    f.render_widget(Paragraph::new(line).style(Style::default().bg(bg)), area);
}

/// Length helper for the key handler: how many rendered diff lines does the
/// current detail view have? Used to clamp the scroll cursor.
pub(crate) fn detail_line_count(record: &ChangeRecord, width: usize) -> usize {
    build_diff_lines(record, width.max(4), Color::Reset).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_record(op: &str, path: &str, before: Option<&str>, after: &str) -> ChangeRecord {
        let added = if after.is_empty() {
            0
        } else {
            after.lines().count().max(1)
        };
        let removed = before
            .map(|b| {
                if b.is_empty() {
                    0
                } else {
                    b.lines().count().max(1)
                }
            })
            .unwrap_or(0);
        ChangeRecord {
            ts: 0,
            op: op.to_string(),
            path: path.to_string(),
            before: before.map(str::to_string),
            after: after.to_string(),
            added,
            removed,
        }
    }

    #[test]
    fn list_row_marks_creation_with_only_added_count() {
        let r = sample_record("write", "new.rs", None, "fn a() {}\n");
        let row = format_list_row(&r, 80);
        assert!(row.contains("WRITE"));
        assert!(row.contains("new.rs"));
        assert!(row.contains("+1"), "row was: {row}");
        assert!(
            !row.contains("-"),
            "creation must not show removed count: {row}"
        );
    }

    #[test]
    fn list_row_includes_added_and_removed_for_edit() {
        let r = sample_record("edit", "src/lib.rs", Some("a\nb\n"), "a\nB\n");
        let row = format_list_row(&r, 80);
        assert!(row.contains("EDIT"));
        assert!(row.contains("+2"));
        assert!(row.contains("-2"));
    }

    #[test]
    fn diff_lines_for_creation_are_all_green_plus() {
        let r = sample_record("write", "new.rs", None, "alpha\nbeta\n");
        let lines = build_diff_lines(&r, 60, Color::Reset);
        assert_eq!(lines.len(), 2);
        for line in &lines {
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(text.starts_with("+ "), "got: {text:?}");
        }
    }

    #[test]
    fn diff_lines_for_edit_show_unified_diff() {
        let r = sample_record(
            "edit",
            "x.rs",
            Some("alpha\nbeta\ngamma\n"),
            "alpha\nBETA\ngamma\n",
        );
        let lines = build_diff_lines(&r, 60, Color::Reset);
        let texts: Vec<String> = lines
            .iter()
            .map(|line| line.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        assert!(texts.iter().any(|t| t.starts_with("- beta")));
        assert!(texts.iter().any(|t| t.starts_with("+ BETA")));
        assert!(texts.iter().any(|t| t.starts_with("  alpha")));
    }
}
