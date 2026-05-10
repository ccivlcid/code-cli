//! Slash-command menu rendered above the input when the user types `/`.
//!
//! Scrolls through `app.menu_items` keeping at most 10 rows visible. The
//! selected row is highlighted with `clr().assistant` so it pops against
//! the dark menu background.

use crate::{App, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem},
};

use super::super::overlay_shared::fit_line;

pub(crate) fn render_command_menu(f: &mut Frame, app: &App, input_area: Rect) {
    if input_area.width < 8 || input_area.y == 0 {
        return;
    }
    let max_visible: usize = 10;
    let visible_count = app.menu_items.len().min(max_visible);
    let menu_height = (visible_count as u16 + 2).min(12);
    let menu_width = 120u16.min(input_area.width.saturating_sub(2));
    let menu_y = input_area.y.saturating_sub(menu_height);
    let menu_area = Rect {
        x: input_area.x + 1,
        y: menu_y,
        width: menu_width,
        height: menu_height.min(input_area.y.saturating_sub(menu_y)),
    };
    f.render_widget(Clear, menu_area);

    let bg = Color::Rgb(30, 30, 30);
    let items = build_menu_items(app, bg, max_visible, menu_width.saturating_sub(2) as usize);
    let menu = List::new(items).style(Style::default().bg(bg)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(clr().accent).bg(bg))
            .title(Span::styled(
                " / Commands ",
                Style::default()
                    .fg(clr().accent)
                    .add_modifier(Modifier::BOLD),
            ))
            .title_alignment(Alignment::Left),
    );
    f.render_widget(menu, menu_area);
}

fn build_menu_items(
    app: &App,
    bg: Color,
    max_visible: usize,
    row_width: usize,
) -> Vec<ListItem<'static>> {
    let sel_style = Style::default()
        .fg(Color::Black)
        .bg(clr().assistant)
        .add_modifier(Modifier::BOLD);
    let command_width = 19usize;
    let desc_width = row_width.saturating_sub(command_width + 1);
    app.menu_items
        .iter()
        .enumerate()
        .skip(app.menu_scroll)
        .take(max_visible)
        .map(|(i, cmd)| {
            let desc = fit_line(&cmd.description, desc_width);
            if i == app.menu_selected {
                ListItem::new(Line::from(vec![
                    Span::styled(format!(" {:18}", cmd.name), sel_style),
                    Span::styled(format!(" {}", desc), sel_style),
                ]))
            } else {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!(" {:18}", cmd.name),
                        Style::default().fg(Color::White).bg(bg),
                    ),
                    Span::styled(format!(" {}", desc), Style::default().fg(clr().dim).bg(bg)),
                ]))
            }
        })
        .collect()
}
