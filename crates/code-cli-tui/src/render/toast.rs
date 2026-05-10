//! Transient one-line notifications.

use crate::{App, clr};
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::Span,
    widgets::{Clear, Paragraph},
};
use unicode_width::UnicodeWidthStr;

pub(crate) fn render_toast(f: &mut Frame, app: &App, messages_area: Rect) {
    let Some(toast) = &app.toast else {
        return;
    };
    if messages_area.width == 0 || messages_area.height == 0 {
        return;
    }

    let text = format!(" {} ", toast.message);
    let text_width = UnicodeWidthStr::width(text.as_str()) as u16;
    let width = text_width.min(messages_area.width).max(1);
    let x = messages_area.x + messages_area.width.saturating_sub(width) / 2;
    let y = messages_area
        .y
        .saturating_add(messages_area.height.saturating_sub(1));
    let area = Rect {
        x,
        y,
        width,
        height: 1,
    };

    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(Span::styled(
            text,
            Style::default().fg(clr().text).bg(clr().user_bg),
        )),
        area,
    );
}
