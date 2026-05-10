//! Interview prompt modal — Socratic question shown above the input.
//!
//! Built once per turn from the engine's `InterviewPrompt` struct and
//! truncated to fit the remaining vertical space, leaving room for the
//! input + status bar.

use crate::clr;
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use super::super::overlay_shared::{centered_rect, fit_line};
use super::shared::{render_tiny_overlay_hint, wrap_plain_line};
use crate::App;

pub(crate) fn render_interview_prompt(f: &mut Frame, app: &App, messages_area: Rect) {
    let Some(prompt) = &app.interview_prompt else {
        return;
    };
    let Some(question) = prompt.question.as_deref() else {
        return;
    };
    if messages_area.width < 36 || messages_area.height < 8 {
        render_tiny_overlay_hint(f, messages_area, "Resize terminal for interview prompt");
        return;
    }

    let width = 88u16.min(messages_area.width.saturating_sub(4)).max(36);
    let body_width = width.saturating_sub(4) as usize;
    let bg = Color::Rgb(24, 28, 34);
    let body_bg = Color::Rgb(31, 35, 42);
    let mut lines = build_interview_lines(prompt, question, body_width, bg, body_bg);
    let max_height = messages_area.height.min(18);
    let height = (lines.len() as u16 + 2).clamp(8, max_height);
    truncate_interview_lines(&mut lines, height.saturating_sub(2) as usize, bg);

    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(clr().accent).bg(bg))
        .title(Span::styled(
            " Interview ",
            Style::default()
                .fg(clr().accent)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .style(Style::default().bg(bg)),
        area,
    );
}

fn build_interview_lines(
    prompt: &crate::InterviewPrompt,
    question: &str,
    width: usize,
    bg: Color,
    body_bg: Color,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    lines.push(Line::from(Span::styled(
        format!(" {} interview -> {}", prompt.project_kind, prompt.spec_path),
        Style::default().fg(clr().dim).bg(bg),
    )));
    if let Some(header) = prompt.header.as_deref() {
        lines.push(Line::from(Span::styled(
            format!(" {}", fit_line(header, width)),
            Style::default().fg(clr().system).bg(bg),
        )));
    }
    lines.push(Line::from(""));
    for raw in question.lines() {
        if raw.trim().is_empty() {
            lines.push(Line::from(Span::styled(" ", Style::default().bg(body_bg))));
            continue;
        }
        for wrapped in wrap_plain_line(raw.trim(), width) {
            lines.push(Line::from(Span::styled(
                format!(" {}", wrapped),
                Style::default().fg(clr().text).bg(body_bg),
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        " Type the answer below. Enter to send.",
        Style::default().fg(Color::Rgb(180, 180, 180)).bg(bg),
    )));
    lines
}

fn truncate_interview_lines(lines: &mut Vec<Line<'static>>, max_lines: usize, bg: Color) {
    if lines.len() <= max_lines || max_lines < 3 {
        return;
    }
    lines.truncate(max_lines.saturating_sub(1));
    lines.push(Line::from(Span::styled(
        " ...",
        Style::default().fg(clr().dim).bg(bg),
    )));
}
