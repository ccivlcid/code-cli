//! Three-row panel header: tab bar, status line, separator.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{App, SidePanelTab, clr};

use super::i18n::tab_title;
use super::status::{compact_status_line, workspace_health};
use super::text::{fit_text, pad_right};

pub(super) fn header_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let health = workspace_health(app);
    vec![
        tab_bar(app.workspace.active_tab, width, app.lang()),
        compact_status_line(app, &health, width),
        separator_line(width),
    ]
}

pub(super) fn tab_bar(active: SidePanelTab, width: usize, lang: &str) -> Line<'static> {
    if width == 0 {
        return Line::default();
    }
    let slot_widths = tab_slot_widths(width);
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (idx, tab) in SidePanelTab::ALL.iter().enumerate() {
        let Some(span) = tab_span(idx, *tab, active, slot_widths[idx], lang) else {
            continue;
        };
        spans.push(span);
        if idx < SidePanelTab::ALL.len() - 1 && spans_width(&spans) < width {
            spans.push(Span::raw(" "));
        }
    }

    let line = Line::from(spans);
    if line.width() > width {
        return Line::from(Span::styled(
            fit_text(tab_title(active, lang), width),
            Style::default().fg(clr().text),
        ));
    }
    line
}

fn tab_span(
    idx: usize,
    tab: SidePanelTab,
    active: SidePanelTab,
    slot_width: usize,
    lang: &str,
) -> Option<Span<'static>> {
    if slot_width == 0 {
        return None;
    }
    let text_width = if idx < SidePanelTab::ALL.len() - 1 {
        slot_width.saturating_sub(1)
    } else {
        slot_width
    };
    if text_width == 0 {
        return None;
    }
    let label = fit_text(&format!("{} {}", idx + 1, tab_title(tab, lang)), text_width);
    let label = pad_right(&label, text_width);
    let style = if tab == active {
        Style::default()
            .fg(clr().text)
            .bg(clr().user_bg)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(clr().dim)
    };
    Some(Span::styled(label, style))
}

fn tab_slot_widths(width: usize) -> [usize; 4] {
    let base = width / SidePanelTab::ALL.len();
    let mut remainder = width % SidePanelTab::ALL.len();
    let mut slots = [base; 4];
    for slot in &mut slots {
        if remainder > 0 {
            *slot += 1;
            remainder -= 1;
        }
    }
    slots
}

fn spans_width(spans: &[Span<'_>]) -> usize {
    spans
        .iter()
        .map(|span| UnicodeWidthStr::width(span.content.as_ref()))
        .sum()
}

pub(super) fn separator_line(width: usize) -> Line<'static> {
    let len = width.min(48);
    Line::from(Span::styled(
        "\u{2500}".repeat(len),
        // Theme-aware so the divider stays visible on light terminals.
        Style::default().fg(crate::clr().border),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_bar_respects_available_width() {
        for width in [0, 1, 4, 12, 18, 34, 44] {
            let line = tab_bar(SidePanelTab::Activity, width, "en");
            assert!(line.width() <= width);
        }
    }

    #[test]
    fn separator_respects_available_width() {
        for width in [0, 1, 7, 8, 40, 80] {
            let line = separator_line(width);
            assert!(line.width() <= width);
        }
    }
}
