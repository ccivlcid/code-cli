//! Reverse-i-search style history search overlay (Ctrl+R).

use super::shared::handle_workspace_key;
use crate::App;
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_history_search(app: &mut App, key: crossterm::event::KeyEvent) {
    if handle_workspace_key(app, key) {
        return;
    }
    match key.code {
        KeyCode::Esc => {
            app.history_search = None;
        }
        KeyCode::Enter => {
            if let Some(hs) = app.history_search.take() {
                app.input_set(hs.matched_text);
            }
        }
        KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => {
            advance_match(app);
        }
        KeyCode::Backspace => {
            pop_query_char(app);
            refresh_match(app);
        }
        KeyCode::Char(c) => {
            push_query_char(app, c);
            refresh_match(app);
        }
        _ => {}
    }
}

fn advance_match(app: &mut App) {
    let Some(hs) = &app.history_search else {
        return;
    };
    let query = hs.query.clone();
    let next_idx = hs.match_index + 1;
    if let Some(found) = app.search_history(&query, next_idx)
        && let Some(hs) = app.history_search.as_mut()
    {
        hs.match_index = next_idx;
        hs.matched_text = found;
    }
}

fn pop_query_char(app: &mut App) {
    if let Some(hs) = &mut app.history_search {
        hs.query.pop();
        hs.match_index = 0;
    }
}

fn push_query_char(app: &mut App, c: char) {
    if let Some(hs) = &mut app.history_search {
        hs.query.push(c);
        hs.match_index = 0;
    }
}

fn refresh_match(app: &mut App) {
    let query = app
        .history_search
        .as_ref()
        .map(|h| h.query.clone())
        .unwrap_or_default();
    let matched = app.search_history(&query, 0).unwrap_or_default();
    if let Some(hs) = &mut app.history_search {
        hs.matched_text = matched;
    }
}
