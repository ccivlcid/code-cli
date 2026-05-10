//! MCP manager overlay key handling.

use crate::mcp_ui::{
    McpUiView, accept_preview, accept_remove, confirm_remove, edit_preview, open_mcp_custom,
    reload_selected, selected_index, sorted_server_names, submit_command, submit_name,
};
use crate::{App, PendingAction};
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_mcp_ui(app: &mut App, key: crossterm::event::KeyEvent) {
    let Some(view) = app.overlays.mcp_ui.as_ref().map(|ui| &ui.view) else {
        return;
    };
    match view {
        McpUiView::Dashboard => handle_dashboard_key(app, key),
        McpUiView::CustomName => handle_name_key(app, key),
        McpUiView::CustomCommand { .. } => handle_command_key(app, key),
        McpUiView::CustomPreview(_) => handle_preview_key(app, key),
        McpUiView::ConfirmRemove { .. } => handle_remove_key(app, key),
    }
}

fn handle_dashboard_key(app: &mut App, key: crossterm::event::KeyEvent) {
    match key.code {
        KeyCode::Esc => app.overlays.mcp_ui = None,
        KeyCode::Up => select_prev(app),
        KeyCode::Down => select_next(app),
        KeyCode::Char('a') | KeyCode::Char('c') => open_mcp_custom(app),
        KeyCode::Char('r') | KeyCode::Char('t') => reload_selected(app),
        KeyCode::Char('R') => app.pending_action = Some(PendingAction::McpReload(None)),
        KeyCode::Char('d') => confirm_remove(app),
        _ => {}
    }
}

fn handle_name_key(app: &mut App, key: crossterm::event::KeyEvent) {
    match key.code {
        KeyCode::Esc => app.overlays.mcp_ui = None,
        KeyCode::Enter => submit_name(app),
        _ => edit_text(app, key),
    }
}

fn handle_command_key(app: &mut App, key: crossterm::event::KeyEvent) {
    match key.code {
        KeyCode::Esc => app.overlays.mcp_ui = None,
        KeyCode::Enter => submit_command(app),
        _ => edit_text(app, key),
    }
}

fn handle_preview_key(app: &mut App, key: crossterm::event::KeyEvent) {
    match key.code {
        KeyCode::Esc => app.overlays.mcp_ui = None,
        KeyCode::Enter => accept_preview(app),
        KeyCode::Char('e') | KeyCode::BackTab => edit_preview(app),
        _ => {}
    }
}

fn handle_remove_key(app: &mut App, key: crossterm::event::KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            if let Some(ui) = &mut app.overlays.mcp_ui {
                ui.view = McpUiView::Dashboard;
            }
        }
        KeyCode::Enter => accept_remove(app),
        _ => {}
    }
}

fn edit_text(app: &mut App, key: crossterm::event::KeyEvent) {
    let Some(ui) = &mut app.overlays.mcp_ui else {
        return;
    };
    match (key.code, key.modifiers) {
        (KeyCode::Char(c), KeyModifiers::NONE | KeyModifiers::SHIFT) => ui.insert_char(c),
        (KeyCode::Backspace, _) => ui.backspace(),
        (KeyCode::Left, _) => ui.cursor = ui.cursor.saturating_sub(1),
        (KeyCode::Right, _) => ui.cursor = (ui.cursor + 1).min(ui.input.chars().count()),
        (KeyCode::Home, _) | (KeyCode::Char('a'), KeyModifiers::CONTROL) => ui.cursor = 0,
        (KeyCode::End, _) | (KeyCode::Char('e'), KeyModifiers::CONTROL) => {
            ui.cursor = ui.input.chars().count();
        }
        (KeyCode::Char('u'), KeyModifiers::CONTROL) => clear_to_start(ui),
        _ => {}
    }
}

fn clear_to_start(ui: &mut crate::mcp_ui::McpUi) {
    let byte_pos = ui
        .input
        .char_indices()
        .nth(ui.cursor)
        .map(|(idx, _)| idx)
        .unwrap_or(ui.input.len());
    ui.input.replace_range(..byte_pos, "");
    ui.cursor = 0;
}

fn select_prev(app: &mut App) {
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.selected = ui.selected.saturating_sub(1);
    }
}

fn select_next(app: &mut App) {
    let max = sorted_server_names(app).len().saturating_sub(1);
    let next = (selected_index(app) + 1).min(max);
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.selected = next;
    }
}
