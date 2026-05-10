//! Helpers shared by multiple overlays.
//!
//! `render_tiny_overlay_hint` is the fallback drawn at the bottom of the
//! messages area when the terminal is too narrow to host the full modal.
//! `wrap_plain_line` (+ `push_word_or_split` / `split_long_word`) wraps a
//! single line of plain text to a width budget while respecting visual
//! widths — used by both the interview prompt and the permission summary.

use crate::clr;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::super::overlay_shared::fit_line;

pub(super) fn render_tiny_overlay_hint(f: &mut Frame, area: Rect, message: &str) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let bg = Color::Rgb(25, 25, 35);
    let text = fit_line(message, area.width as usize);
    let hint_area = Rect {
        x: area.x,
        y: area.bottom().saturating_sub(1),
        width: area.width,
        height: 1,
    };
    f.render_widget(Clear, hint_area);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::default().fg(clr().accent).bg(bg),
        )))
        .style(Style::default().bg(bg)),
        hint_area,
    );
}

pub(super) fn wrap_plain_line(line: &str, max_width: usize) -> Vec<String> {
    let max_width = max_width.max(8);
    if line.is_empty() {
        return vec![String::new()];
    }

    let mut wrapped = Vec::new();
    let mut current = String::new();

    for word in line.split_whitespace() {
        if current.is_empty() {
            push_word_or_split(word, max_width, &mut current, &mut wrapped);
            continue;
        }

        if current.width() + 1 + word.width() <= max_width {
            current.push(' ');
            current.push_str(word);
        } else {
            wrapped.push(std::mem::take(&mut current));
            push_word_or_split(word, max_width, &mut current, &mut wrapped);
        }
    }

    if !current.is_empty() {
        wrapped.push(current);
    }
    if wrapped.is_empty() {
        wrapped.push(String::new());
    }
    wrapped
}

fn push_word_or_split(
    word: &str,
    max_width: usize,
    current: &mut String,
    wrapped: &mut Vec<String>,
) {
    if word.width() <= max_width {
        current.push_str(word);
        return;
    }

    for chunk in split_long_word(word, max_width) {
        if current.is_empty() {
            *current = chunk;
        } else {
            wrapped.push(std::mem::take(current));
            *current = chunk;
        }
    }
}

fn split_long_word(word: &str, max_width: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut width = 0usize;

    for ch in word.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if width + ch_width > max_width && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
            width = 0;
        }
        current.push(ch);
        width += ch_width;
    }

    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}
