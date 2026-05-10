use crate::{App, Picker, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem},
};
use unicode_width::UnicodeWidthStr;

use super::overlay_shared::{centered_rect, fit_line};

pub(crate) fn render_picker(f: &mut Frame, app: &App, messages_area: Rect) {
    let picker = match &app.overlays.picker {
        Some(p) => p,
        None => return,
    };
    // Width: prefer 72 cols, floor at 24 cols for usability, but never
    // exceed the messages pane minus the rounded border margin. Old order
    // was `.min(72).max(width.min(24))`, which on width=22 produced
    // picker_width=22 (== full pane width), making the picker overlap the
    // pane border instead of leaving the saturating_sub(2) margin.
    let inner = messages_area.width.saturating_sub(2);
    let picker_width = inner.min(72).max(24.min(inner));
    let visible_count = picker.items.len().min(12);
    let picker_height = (visible_count as u16 + 2)
        .min(messages_area.height)
        .max(messages_area.height.min(3));
    if picker_width == 0 || picker_height == 0 {
        return;
    }
    let picker_area = centered_rect(messages_area, picker_width, picker_height);
    f.render_widget(Clear, picker_area);

    let bg = Color::Rgb(30, 30, 30);
    let inner_width = picker_width.saturating_sub(2) as usize;
    let items = build_picker_items(picker, bg, inner_width);
    let title = if picker.filter.is_empty() {
        format!(
            " {} {}/{} ",
            picker.title,
            picker.selected.saturating_add(1).min(picker.items.len()),
            picker.items.len()
        )
    } else {
        format!(
            " {}: {} {}/{} ",
            picker.title,
            picker.filter,
            picker.selected.saturating_add(1).min(picker.items.len()),
            picker.items.len()
        )
    };
    let title = fit_line(&title, picker_width as usize);
    let list = List::new(items).style(Style::default().bg(bg)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(clr().prompt).bg(bg))
            .title(Span::styled(
                title,
                Style::default()
                    .fg(clr().prompt)
                    .add_modifier(Modifier::BOLD),
            ))
            .title_alignment(Alignment::Center),
    );
    f.render_widget(list, picker_area);
}

fn build_picker_items(picker: &Picker, bg: Color, row_width: usize) -> Vec<ListItem<'static>> {
    // Selection style: black text on the brand-orange `clr().assistant`
    // (RGB 215,119,87). Verified contrast ratio ≈ 6.62:1, comfortably above
    // WCAG AA (4.5:1) for normal text — keep this pairing if either side
    // changes, or re-measure.
    let sel_style = Style::default()
        .fg(Color::Black)
        .bg(clr().assistant)
        .add_modifier(Modifier::BOLD);
    let marker_width = 3usize;
    let text_width = row_width.saturating_sub(marker_width);
    picker
        .items
        .iter()
        .enumerate()
        .skip(picker.scroll)
        .take(12)
        .map(|(i, item)| {
            if item.is_separator {
                let label = fit_line(&item.label, row_width);
                return ListItem::new(Line::from(vec![Span::styled(
                    label,
                    Style::default()
                        .fg(clr().dim)
                        .bg(bg)
                        .add_modifier(Modifier::DIM),
                )]));
            }
            let label_width = item.label.width();
            let (label, hint) = if label_width >= text_width || item.hint.is_empty() {
                (fit_line(&item.label, text_width), String::new())
            } else {
                let hint_width = text_width.saturating_sub(label_width);
                (
                    item.label.clone(),
                    fit_line(&format!("  {}", item.hint), hint_width),
                )
            };
            if i == picker.selected {
                ListItem::new(Line::from(vec![
                    Span::styled(" \u{25B6} ", sel_style),
                    Span::styled(label, sel_style),
                    Span::styled(hint, sel_style),
                ]))
            } else {
                ListItem::new(Line::from(vec![
                    Span::styled("   ", Style::default().bg(bg)),
                    Span::styled(label, Style::default().fg(Color::White).bg(bg)),
                    Span::styled(hint, Style::default().fg(clr().dim).bg(bg)),
                ]))
            }
        })
        .collect()
}
