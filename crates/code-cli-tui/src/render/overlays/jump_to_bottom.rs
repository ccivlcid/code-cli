//! Jump-to-bottom pill rendered at the foot of the messages area when
//! the user has scrolled away from the latest line.
//!
//! Switches color and label when there are unseen messages so the user
//! sees the new-message count without needing to scroll.

use crate::{ActivityStatus, App, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

pub(crate) fn render_jump_to_bottom(f: &mut Frame, app: &App, messages_area: Rect) {
    if messages_area.width == 0 || messages_area.height == 0 {
        return;
    }
    let text = if app.unseen_messages > 0 {
        format!(
            " {} {} \u{2193} ",
            app.unseen_messages,
            if app.unseen_messages == 1 {
                "new message"
            } else {
                "new messages"
            }
        )
    } else {
        " Jump to bottom \u{2193} ".to_string()
    };

    let pill_width = text.width() as u16 + 2;
    let pill_x = messages_area.x + (messages_area.width.saturating_sub(pill_width)) / 2;
    let pill_y = messages_area.y + messages_area.height.saturating_sub(2);

    let pill_area = Rect {
        x: pill_x,
        y: pill_y,
        width: pill_width.min(messages_area.width),
        height: 1,
    };

    let bg = if app.unseen_messages > 0 {
        Color::Rgb(60, 50, 30)
    } else {
        Color::Rgb(40, 40, 40)
    };
    let fg = if app.unseen_messages > 0 {
        clr().system
    } else {
        clr().dim
    };

    let pill = Paragraph::new(Line::from(Span::styled(
        text,
        Style::default().fg(fg).bg(bg),
    )))
    .alignment(Alignment::Center);

    f.render_widget(pill, pill_area);
}

// `render_turn_notice` (formerly a floating overlay covering the bottom of
// the messages area) was removed in favour of an animated segment in the
// bottom status bar — see `render::status::turn_notice_segment`. The
// overlay covered the input box and the last assistant message during long
// turns, which made the input invisible while the model was thinking. The
// spinner-in-status-bar variant keeps the same information visible and
// stable without occluding anything.
#[allow(dead_code)]
fn notice_style(status: ActivityStatus) -> (Color, &'static str) {
    match status {
        ActivityStatus::Running => (Color::Rgb(215, 149, 117), "Working"),
        ActivityStatus::Success => (clr().success, "Done"),
        ActivityStatus::Error => (clr().error, "Needs attention"),
        ActivityStatus::Interrupted => (clr().dim, "Stopped"),
        ActivityStatus::Info => (clr().dim, "Info"),
    }
}
