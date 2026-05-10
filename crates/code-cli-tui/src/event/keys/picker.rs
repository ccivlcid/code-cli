//! Picker overlay (command palette + selection menus).

use super::super::picker::{apply_picker_selection, keep_picker_selection_visible};
use super::shared::handle_workspace_key;
use crate::{App, Picker, PickerAction, Toast, command_palette_items, refresh_mention_picker};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use crossterm::event::{KeyCode, KeyModifiers};

const VISIBLE_COUNT: usize = 12;

pub(crate) fn handle_key_picker(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    if handle_workspace_key(app, key) {
        return None;
    }
    if key.code == KeyCode::BackTab {
        crate::cycle_approval_policy(app);
        return None;
    }
    let lang = app.lang().to_string();
    let cwd = app.cwd.clone();
    if key.code == KeyCode::Char('d') && key.modifiers == KeyModifiers::CONTROL {
        toggle_favorite_for_selected(app, &lang);
        return None;
    }
    let recents = app.command_recents.clone();
    let favorites = app.command_favorites.clone();
    let skill_commands = crate::commands::skill_command_items(&app.skill_registry);
    let picker = app.overlays.picker.as_mut()?;
    if handle_picker_navigation(picker, key.code) {
        keep_picker_selection_visible(picker, VISIBLE_COUNT);
        return None;
    }
    if handle_picker_filter_input(
        picker,
        key,
        &lang,
        &cwd,
        &recents,
        &favorites,
        &skill_commands,
    ) {
        keep_picker_selection_visible(picker, VISIBLE_COUNT);
        return None;
    }
    match key.code {
        KeyCode::Esc => {
            app.overlays.picker = None;
        }
        KeyCode::Enter => {
            let picker_ref = app.overlays.picker.as_ref()?;
            let on_separator = picker_ref
                .items
                .get(picker_ref.selected)
                .is_some_and(|item| item.is_separator);
            if on_separator {
                return None;
            }
            let picked = app.overlays.picker.take()?;
            apply_picker_selection(app, picked, event_rx);
        }
        _ => {}
    }
    if let Some(picker) = &mut app.overlays.picker {
        keep_picker_selection_visible(picker, VISIBLE_COUNT);
    }
    None
}

fn handle_picker_navigation(picker: &mut Picker, code: KeyCode) -> bool {
    match code {
        KeyCode::Up => {
            move_selection(picker, -1);
        }
        KeyCode::Down => {
            move_selection(picker, 1);
        }
        KeyCode::PageUp => {
            picker.selected = picker.selected.saturating_sub(VISIBLE_COUNT);
            ensure_selectable(picker, -1);
        }
        KeyCode::PageDown => {
            picker.selected =
                (picker.selected + VISIBLE_COUNT).min(picker.items.len().saturating_sub(1));
            ensure_selectable(picker, 1);
        }
        KeyCode::Home => {
            picker.selected = 0;
            ensure_selectable(picker, 1);
        }
        KeyCode::End => {
            picker.selected = picker.items.len().saturating_sub(1);
            ensure_selectable(picker, -1);
        }
        _ => return false,
    }
    true
}

/// Move `picker.selected` by `delta`, skipping over separator entries.
fn move_selection(picker: &mut Picker, delta: i32) {
    if picker.items.is_empty() {
        return;
    }
    let mut idx = picker.selected as i32;
    let len = picker.items.len() as i32;
    loop {
        idx += delta;
        if idx < 0 || idx >= len {
            return;
        }
        if !picker.items[idx as usize].is_separator {
            picker.selected = idx as usize;
            return;
        }
    }
}

/// After a jump (PageUp/Home/etc), nudge off a separator in `direction` (1
/// forward, -1 backward) so the cursor never lands on a divider.
fn ensure_selectable(picker: &mut Picker, direction: i32) {
    if picker.items.is_empty() {
        return;
    }
    if !picker.items[picker.selected].is_separator {
        return;
    }
    let len = picker.items.len() as i32;
    let mut idx = picker.selected as i32;
    while idx >= 0 && idx < len && picker.items[idx as usize].is_separator {
        idx += direction;
    }
    if idx < 0 || idx >= len {
        // Wrap the other way if the chosen direction is dead-ended.
        let mut back = picker.selected as i32;
        while back >= 0 && back < len && picker.items[back as usize].is_separator {
            back -= direction;
        }
        if (0..len).contains(&back) {
            picker.selected = back as usize;
        }
        return;
    }
    picker.selected = idx as usize;
}

fn handle_picker_filter_input(
    picker: &mut Picker,
    key: crossterm::event::KeyEvent,
    lang: &str,
    cwd: &str,
    recents: &[String],
    favorites: &[String],
    skill_commands: &[crate::SlashCommandItem],
) -> bool {
    if !matches!(
        picker.action,
        PickerAction::RunCommand | PickerAction::InsertMention
    ) {
        return false;
    }
    match key.code {
        KeyCode::Backspace => {
            picker.filter.pop();
        }
        KeyCode::Char(c)
            if key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT =>
        {
            picker.filter.push(c);
        }
        _ => return false,
    }
    match picker.action {
        PickerAction::RunCommand => {
            refresh_command_picker(picker, lang, recents, favorites, skill_commands)
        }
        PickerAction::InsertMention => refresh_mention_picker(picker, cwd),
        _ => {}
    }
    true
}

fn toggle_favorite_for_selected(app: &mut App, lang: &str) {
    let Some(command) = app.overlays.picker.as_ref().and_then(|picker| {
        matches!(picker.action, PickerAction::RunCommand)
            .then(|| {
                picker
                    .items
                    .get(picker.selected)
                    .map(|item| item.value.clone())
            })
            .flatten()
    }) else {
        return;
    };
    let added = app.toggle_command_favorite(&command);
    app.toast = Some(Toast::new(
        if added {
            format!("favorite added: {command}")
        } else {
            format!("favorite removed: {command}")
        },
        std::time::Duration::from_secs(3),
    ));
    let recents = app.command_recents.clone();
    let favorites = app.command_favorites.clone();
    let skill_commands = crate::commands::skill_command_items(&app.skill_registry);
    if let Some(picker) = &mut app.overlays.picker {
        refresh_command_picker(picker, lang, &recents, &favorites, &skill_commands);
    }
}

fn refresh_command_picker(
    picker: &mut Picker,
    lang: &str,
    recents: &[String],
    favorites: &[String],
    skill_commands: &[crate::SlashCommandItem],
) {
    picker.items = command_palette_items(&picker.filter, lang, recents, favorites, skill_commands);
    picker.selected = 0;
    picker.scroll = 0;
}
