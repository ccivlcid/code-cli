//! Slash command menu key handler.

use super::shared::handle_workspace_key;
use crate::{App, handle_slash_command, update_menu};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use crossterm::event::KeyCode;

const MENU_VISIBLE_ROWS: usize = 8;

pub(crate) fn handle_key_menu(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    let _ = event_rx;
    if handle_workspace_key(app, key) {
        return None;
    }
    match key.code {
        KeyCode::Esc => app.menu_visible = false,
        KeyCode::Up => menu_select_up(app),
        KeyCode::Down => menu_select_down(app),
        KeyCode::Enter => return handle_menu_enter(app),
        KeyCode::Tab => menu_apply_tab(app),
        KeyCode::Char(c) => {
            app.input_insert(c);
            update_menu(app);
        }
        KeyCode::Backspace => menu_apply_backspace(app),
        _ => {}
    }
    None
}

fn menu_select_up(app: &mut App) {
    if app.menu_selected == 0 {
        return;
    }
    app.menu_selected -= 1;
    if app.menu_selected < app.menu_scroll {
        app.menu_scroll = app.menu_selected;
    }
}

fn menu_select_down(app: &mut App) {
    if app.menu_selected + 1 >= app.menu_items.len() {
        return;
    }
    app.menu_selected += 1;
    if app.menu_selected >= app.menu_scroll + MENU_VISIBLE_ROWS {
        app.menu_scroll = app.menu_selected + 1 - MENU_VISIBLE_ROWS;
    }
}

fn menu_apply_tab(app: &mut App) {
    if let Some(cmd) = app.menu_items.get(app.menu_selected) {
        app.input_set(format!("{} ", cmd.name));
    }
    app.menu_visible = false;
}

fn menu_apply_backspace(app: &mut App) {
    app.input_backspace();
    if !app.input.starts_with('/') {
        app.menu_visible = false;
    } else {
        update_menu(app);
    }
}

fn handle_menu_enter(app: &mut App) -> Option<Result<()>> {
    let cmd = app.menu_items.get(app.menu_selected)?.clone();
    app.menu_visible = false;
    let typed_args = app
        .input
        .trim()
        .strip_prefix(&cmd.name)
        .map(|r| r.trim())
        .unwrap_or("")
        .to_string();
    if cmd.requires_input && typed_args.is_empty() {
        app.input_set(format!("{} ", cmd.name));
        return None;
    }
    let full_input = if typed_args.is_empty() {
        cmd.name
    } else {
        format!("{} {}", cmd.name, typed_args)
    };
    app.input_clear();
    app.input_history.push(full_input.clone());
    if handle_slash_command(app, &full_input) {
        Some(Ok(()))
    } else {
        None
    }
}
