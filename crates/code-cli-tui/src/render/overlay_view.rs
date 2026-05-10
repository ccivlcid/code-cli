//! `/view <path>` overlay — paginated read-only file viewer.
//!
//! Layout: a centred card with a per-row "│NNNN │ <text>" gutter, plus a
//! footer line showing keys and (when active) the search prompt. Search
//! highlights the first match in the visible window; `n`/`N` walk forward/
//! backward through matches.

use crate::{App, FileViewer, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use unicode_width::UnicodeWidthChar;

use super::overlay_shared::{centered_rect, fit_line};

pub(crate) fn render_file_viewer(f: &mut Frame, app: &App, messages_area: Rect) {
    let viewer = match &app.overlays.file_viewer {
        Some(v) => v,
        None => return,
    };

    let width = messages_area
        .width
        .saturating_sub(2)
        .min(140)
        .max(messages_area.width.min(20));
    let height = messages_area
        .height
        .saturating_sub(1)
        .min(34)
        .max(messages_area.height.min(8));
    if width == 0 || height == 0 {
        return;
    }
    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);

    let bg = Color::Rgb(22, 24, 28);
    let border = clr().tool;
    let total_lines = viewer.lines.len();
    let trunc_marker = if viewer.truncated { " (truncated)" } else { "" };
    let title = fit_line(
        &format!(
            " View: {} ({} lines{}) ",
            viewer.display_path, total_lines, trunc_marker
        ),
        width as usize,
    );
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

    render_body(f, viewer, chunks[0], bg);
    render_footer(f, viewer, chunks[1], bg);
}

fn render_body(f: &mut Frame, viewer: &FileViewer, area: Rect, bg: Color) {
    let visible = area.height as usize;
    let total = viewer.lines.len();
    let scroll = (viewer.scroll as usize).min(total.saturating_sub(visible.max(1)));
    let end = (scroll + visible).min(total);

    let gutter_width = gutter_width_for(total);
    let body_width = (area.width as usize).saturating_sub(gutter_width + 1);

    let needle = if viewer.search.is_empty() {
        None
    } else {
        Some(viewer.search.to_lowercase())
    };

    let mut lines = Vec::with_capacity(end - scroll);
    for idx in scroll..end {
        let lineno = idx + 1;
        let raw = &viewer.lines[idx];
        let body = truncate_to_width(raw, body_width);
        let highlight = needle
            .as_ref()
            .map(|n| !n.is_empty() && raw.to_lowercase().contains(n))
            .unwrap_or(false);
        let body_style = if highlight {
            Style::default()
                .fg(clr().success)
                .bg(bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(clr().text).bg(bg)
        };
        let gutter_style = Style::default().fg(clr().dim).bg(bg);
        lines.push(Line::from(vec![
            Span::styled(
                format!(
                    "{:>width$} ",
                    lineno,
                    width = gutter_width.saturating_sub(1)
                ),
                gutter_style,
            ),
            Span::styled(body, body_style),
        ]));
    }
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(bg)), area);
}

fn render_footer(f: &mut Frame, viewer: &FileViewer, area: Rect, bg: Color) {
    let hint = if viewer.search_active {
        format!(" /{}_   Enter confirm   Esc cancel ", viewer.search)
    } else if viewer.search.is_empty() {
        " ↑/↓ scroll   PgUp/PgDn   g/G top/bot   / search   Esc/q close ".to_string()
    } else {
        format!(
            " match: {}   n/N next/prev   c clear   Esc/q close ",
            viewer.search
        )
    };
    let line = Line::from(Span::styled(
        fit_line(&hint, area.width as usize),
        Style::default().fg(clr().dim).bg(bg),
    ));
    f.render_widget(Paragraph::new(line).style(Style::default().bg(bg)), area);
}

fn gutter_width_for(total_lines: usize) -> usize {
    // "9999 " is 5 chars wide; pad to at least 5 so short files still align.
    let digits = total_lines.max(1).to_string().len();
    digits.max(4) + 1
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gutter_width_pads_short_files_and_grows_for_long_files() {
        assert_eq!(gutter_width_for(1), 5);
        assert_eq!(gutter_width_for(99), 5);
        assert_eq!(gutter_width_for(1234), 5);
        assert_eq!(gutter_width_for(99_999), 6);
    }

    #[test]
    fn truncate_to_width_handles_double_width_chars() {
        let s = "한글 테스트 라인";
        let fitted = truncate_to_width(s, 6);
        let width: usize = fitted
            .chars()
            .map(|c| UnicodeWidthChar::width(c).unwrap_or(0))
            .sum();
        assert!(width <= 6, "width {} exceeded cap for {fitted:?}", width);
    }
}
