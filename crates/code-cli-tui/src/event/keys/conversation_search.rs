//! In-conversation text search overlay (Ctrl+F).

use super::super::Term;
use super::shared::handle_workspace_key;
use crate::{
    App, ConversationMatch, ConversationSearch, layout_areas, rendered_line_height,
    rendered_lines_height,
};
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_conversation_search(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    terminal: &mut Term,
) {
    if handle_workspace_key(app, key) {
        return;
    }
    match key.code {
        KeyCode::Esc => {
            app.conversation_search = None;
        }
        KeyCode::Char('?') => {
            app.overlays.help_visible = true;
        }
        KeyCode::Enter if key.modifiers == KeyModifiers::SHIFT => {
            select_conversation_match(app, terminal, -1);
        }
        KeyCode::Enter | KeyCode::Down => {
            select_conversation_match(app, terminal, 1);
        }
        KeyCode::Up => {
            select_conversation_match(app, terminal, -1);
        }
        KeyCode::Backspace => {
            if let Some(search) = &mut app.conversation_search {
                search.query.pop();
            }
            refresh_conversation_search(app, terminal);
        }
        KeyCode::Char(c) if key.modifiers == KeyModifiers::NONE => {
            if let Some(search) = &mut app.conversation_search {
                search.query.push(c);
            }
            refresh_conversation_search(app, terminal);
        }
        _ => {}
    }
}

pub(super) fn open_conversation_search(app: &mut App, terminal: &mut Term) {
    app.conversation_search = Some(ConversationSearch {
        query: String::new(),
        matches: Vec::new(),
        selected: 0,
    });
    refresh_conversation_search(app, terminal);
}

fn refresh_conversation_search(app: &mut App, terminal: &mut Term) {
    let query = app
        .conversation_search
        .as_ref()
        .map(|s| s.query.clone())
        .unwrap_or_default();
    let matches = conversation_matches(app, &query);
    if let Some(search) = &mut app.conversation_search {
        search.matches = matches;
        search.selected = 0;
    }
    scroll_to_conversation_match(app, terminal);
}

fn select_conversation_match(app: &mut App, terminal: &mut Term, delta: isize) {
    if let Some(search) = &mut app.conversation_search {
        let len = search.matches.len();
        if len == 0 {
            return;
        }
        search.selected = if delta.is_negative() {
            search.selected.checked_sub(1).unwrap_or(len - 1)
        } else {
            (search.selected + 1) % len
        };
    }
    scroll_to_conversation_match(app, terminal);
}

fn scroll_to_conversation_match(app: &mut App, terminal: &mut Term) {
    let Some(search) = &app.conversation_search else {
        return;
    };
    let Some(hit) = search.matches.get(search.selected) else {
        return;
    };
    let (height, width) = messages_area_size(app, terminal);
    let target_line = target_line_offset(app, hit.message_index, hit.line_index, width);
    let total_lines = total_rendered_lines(app, width);
    let max_scroll = total_lines.saturating_sub(height);
    app.auto_scroll = false;
    app.scroll = max_scroll.saturating_sub(target_line.saturating_sub(1));
}

fn messages_area_size(app: &App, terminal: &mut Term) -> (u32, u16) {
    terminal
        .size()
        .map(|size| {
            let root = ratatui::layout::Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            };
            let area = layout_areas(app, root).messages;
            (area.height as u32, area.width)
        })
        .unwrap_or((20, app.terminal_width))
}

fn target_line_offset(app: &App, message_index: usize, line_index: usize, width: u16) -> u32 {
    let prior_messages: u32 = app
        .render_cache
        .lines
        .iter()
        .take(message_index)
        .map(|lines| rendered_lines_height(lines, width))
        .sum();
    let prior_lines_in_message: u32 = app
        .render_cache
        .lines
        .get(message_index)
        .map(|lines| {
            lines
                .iter()
                .take(line_index)
                .map(|line| rendered_line_height(line, width))
                .sum()
        })
        .unwrap_or(0);
    prior_messages + prior_lines_in_message
}

fn total_rendered_lines(app: &App, width: u16) -> u32 {
    app.render_cache
        .lines
        .iter()
        .map(|lines| rendered_lines_height(lines, width))
        .sum()
}

fn conversation_matches(app: &App, query: &str) -> Vec<ConversationMatch> {
    let needle = query.to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    app.render_cache
        .lines
        .iter()
        .enumerate()
        .flat_map(|(message_index, lines)| {
            let needle = needle.clone();
            lines
                .iter()
                .enumerate()
                .filter_map(move |(line_index, line)| {
                    let text = line_text(line);
                    if text.to_lowercase().contains(&needle) {
                        Some(ConversationMatch {
                            message_index,
                            line_index,
                            preview: text.trim().to_string(),
                        })
                    } else {
                        None
                    }
                })
        })
        .collect()
}

fn line_text(line: &ratatui::text::Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect::<Vec<_>>()
        .join("")
}
