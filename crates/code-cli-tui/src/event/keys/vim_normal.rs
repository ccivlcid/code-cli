//! Vim normal-mode key handler.

use super::normal::{normal_navigate_history_down, normal_navigate_history_up, normal_submit};
use super::shared::{enter_inserts_newline, handle_ctrl_c, handle_workspace_key};
use crate::{App, ConversationSearch, open_command_palette, update_menu};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_vim_normal(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    if handle_workspace_key(app, key) {
        return None;
    }
    if handle_vim_motion(app, key) {
        return None;
    }
    if handle_vim_simple(app, key) {
        return None;
    }
    handle_vim_command(app, key, event_rx)
}

fn handle_vim_simple(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('i') | KeyCode::Char('a') | KeyCode::Char('A') => {
            app.vim_normal = false;
        }
        KeyCode::Char('x') => app.input_backspace(),
        KeyCode::Char('D') | KeyCode::Char('C') => {
            app.input_clear();
            if key.code == KeyCode::Char('C') {
                app.vim_normal = false;
            }
        }
        _ => return false,
    }
    true
}

fn handle_vim_motion(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('k') | KeyCode::Up => normal_navigate_history_up(app),
        KeyCode::Char('j') | KeyCode::Down => normal_navigate_history_down(app),
        KeyCode::Char('/') | KeyCode::Char(':') => {
            app.input_insert('/');
            update_menu(app);
            app.menu_visible = true;
            app.vim_normal = false;
        }
        _ => return false,
    }
    true
}

fn handle_vim_command(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    match (key.code, key.modifiers) {
        (KeyCode::Enter, _) if enter_inserts_newline(key) => {
            app.input_insert('\n');
        }
        (KeyCode::Enter, _) if !app.input.is_empty() => {
            return normal_submit(app, event_rx);
        }
        (KeyCode::Char('t'), KeyModifiers::CONTROL) => app.open_tool_output_viewer(),
        (KeyCode::Char('p'), KeyModifiers::CONTROL) => open_command_palette(app),
        (KeyCode::Char('f'), KeyModifiers::CONTROL) => {
            app.conversation_search = Some(ConversationSearch {
                query: String::new(),
                matches: Vec::new(),
                selected: 0,
            });
        }
        (KeyCode::Char('?'), KeyModifiers::NONE) => app.overlays.help_visible = true,
        (KeyCode::Char('c'), KeyModifiers::CONTROL) => handle_ctrl_c(app),
        _ => {}
    }
    None
}
