//! Auth-setup modal: pending base URL + pending API key.
//!
//! Activates when the engine asks the runtime to capture provider auth
//! before sending the next message — typically on first run for a
//! provider that needs a key, or when the user hits the `/login` flow.

use crate::{App, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use std::borrow::Cow;
use unicode_width::UnicodeWidthStr;

use super::super::overlay_shared::{centered_rect, fit_line};
use super::shared::render_tiny_overlay_hint;

pub(crate) fn render_auth_setup_prompt(f: &mut Frame, app: &App, messages_area: Rect) {
    if messages_area.width < 36 || messages_area.height < 8 {
        render_tiny_overlay_hint(f, messages_area, "Resize terminal for auth setup");
        return;
    }
    let Some(state) = auth_setup_state(app) else {
        return;
    };

    let width = 72u16.min(messages_area.width.saturating_sub(4));
    let height = 10u16.min(messages_area.height).max(8);
    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);

    let bg = Color::Rgb(22, 24, 32);
    let field_bg = Color::Rgb(34, 36, 48);
    let title = format!(" {} ", state.title);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(clr().accent).bg(bg))
        .title(Span::styled(
            title,
            Style::default()
                .fg(clr().accent)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    let inner = block.inner(area);
    f.render_widget(block.style(Style::default().bg(bg)), area);
    if inner.width < 8 || inner.height < 6 {
        return;
    }

    let field_width = inner.width.saturating_sub(4);
    let field_text = auth_field_text(app, state.mask);
    let display = fit_line(&field_text, field_width as usize);
    let hint = fit_line(state.hint.as_ref(), inner.width.saturating_sub(2) as usize);
    let provider = fit_line(state.provider, inner.width.saturating_sub(2) as usize);
    let lines = vec![
        Line::from(Span::styled(
            format!("  {}", provider),
            Style::default()
                .fg(clr().text)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("  {}", hint),
            Style::default().fg(clr().dim).bg(bg),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("  ", Style::default().bg(bg)),
            Span::styled(
                format!(" {:width$}", display, width = field_width as usize),
                Style::default().fg(clr().text).bg(field_bg),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            state.footer,
            Style::default().fg(Color::Rgb(180, 180, 180)).bg(bg),
        )),
    ];
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(bg)), inner);

    let cursor_col = auth_cursor_col(app, state.mask).min(field_width as usize);
    let cursor_x = inner.x + 3 + cursor_col as u16;
    let cursor_y = inner.y + 3;
    f.set_cursor_position((cursor_x.min(inner.right().saturating_sub(2)), cursor_y));
}

struct AuthSetupState<'a> {
    title: &'static str,
    provider: &'a str,
    hint: Cow<'a, str>,
    footer: &'static str,
    mask: bool,
}

fn auth_setup_state(app: &App) -> Option<AuthSetupState<'_>> {
    if let Some(pending) = &app.pending_base_url {
        return Some(AuthSetupState {
            title: "Endpoint URL",
            provider: &pending.label,
            hint: Cow::Borrowed(if pending.current_url.is_some() {
                "Confirm or edit the endpoint URL."
            } else {
                "Enter endpoint URL, e.g. http://localhost:8000/v1."
            }),
            footer: " Enter to continue | Esc to cancel",
            mask: false,
        });
    }
    app.pending_api_key.as_ref().map(|pending| AuthSetupState {
        title: "API Key",
        provider: &pending.label,
        hint: Cow::Borrowed(if pending.allow_empty {
            "Paste a key, or leave empty to keep/skip."
        } else {
            "Paste the API key for this provider."
        }),
        footer: if pending.allow_empty {
            " Enter to save/skip | Esc to cancel"
        } else {
            " Enter to save | Esc to cancel"
        },
        mask: true,
    })
}

fn auth_field_text(app: &App, mask: bool) -> String {
    if mask {
        "*".repeat(app.input.chars().count())
    } else if app.input.is_empty() {
        String::new()
    } else {
        app.input.clone()
    }
}

fn auth_cursor_col(app: &App, mask: bool) -> usize {
    if mask {
        app.input.chars().take(app.cursor).count()
    } else {
        app.input
            .chars()
            .take(app.cursor)
            .collect::<String>()
            .width()
    }
}
