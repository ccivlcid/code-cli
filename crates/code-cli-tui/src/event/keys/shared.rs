//! Shared key handling helpers used across mode handlers.

use crate::{App, ChatMessage, SidePanelTab, i18n};
use crossterm::event::{KeyCode, KeyModifiers};

pub(super) fn enter_inserts_newline(key: crossterm::event::KeyEvent) -> bool {
    key.code == KeyCode::Enter
        && (key.modifiers.contains(KeyModifiers::SHIFT)
            || key.modifiers.contains(KeyModifiers::ALT))
}

pub(super) fn handle_workspace_key(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    if let Some(tab) = workspace_tab_shortcut(key) {
        focus_tab(app, tab);
        return true;
    }
    match (key.code, key.modifiers) {
        (KeyCode::Char('b'), KeyModifiers::CONTROL) => toggle_side_panel(app),
        (KeyCode::Char('['), KeyModifiers::ALT) => {
            app.workspace.previous_tab();
            show_side_panel(app);
        }
        (KeyCode::Char(']'), KeyModifiers::ALT) => {
            app.workspace.next_tab();
            show_side_panel(app);
        }
        (KeyCode::Up, KeyModifiers::ALT) => {
            app.workspace.scroll_side_panel_up(1);
            show_side_panel(app);
        }
        (KeyCode::Down, KeyModifiers::ALT) => {
            app.workspace.scroll_side_panel_down(1);
            show_side_panel(app);
        }
        (KeyCode::PageUp, KeyModifiers::ALT) => {
            app.workspace.scroll_side_panel_up(8);
            show_side_panel(app);
        }
        (KeyCode::PageDown, KeyModifiers::ALT) => {
            app.workspace.scroll_side_panel_down(8);
            show_side_panel(app);
        }
        (KeyCode::Char('r') | KeyCode::Char('R'), KeyModifiers::ALT) => {
            focus_tab(app, SidePanelTab::Activity);
            crate::commands::retry_failed_subagents(app);
        }
        _ => return false,
    }
    true
}

fn workspace_tab_shortcut(key: crossterm::event::KeyEvent) -> Option<SidePanelTab> {
    let tab = match key.code {
        KeyCode::Char('1') | KeyCode::Char('!') => SidePanelTab::Activity,
        KeyCode::Char('2') | KeyCode::Char('@') => SidePanelTab::Files,
        KeyCode::Char('3') | KeyCode::Char('#') => SidePanelTab::Checks,
        KeyCode::Char('4') | KeyCode::Char('$') => SidePanelTab::Context,
        _ => return None,
    };
    if key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT) {
        Some(tab)
    } else {
        None
    }
}

fn focus_tab(app: &mut App, tab: SidePanelTab) {
    app.workspace.set_tab(tab);
    show_side_panel(app);
}

fn show_side_panel(app: &mut App) {
    if !app.workspace.side_panel_visible {
        app.workspace.side_panel_visible = true;
        app.render_cache.lines.clear();
    }
}

fn toggle_side_panel(app: &mut App) {
    app.workspace.side_panel_visible = !app.workspace.side_panel_visible;
    app.render_cache.lines.clear();
}

/// Handle scroll navigation keys. Returns true if key was handled.
pub(super) fn handle_scroll_key(app: &mut App, code: KeyCode, page_size: u32) -> bool {
    match code {
        KeyCode::Up => {
            app.auto_scroll = false;
            app.scroll = app.scroll.saturating_add(1);
        }
        KeyCode::Down => {
            app.scroll = app.scroll.saturating_sub(1);
            if app.scroll == 0 {
                app.jump_to_bottom();
            }
        }
        KeyCode::PageUp => {
            app.auto_scroll = false;
            app.scroll = app.scroll.saturating_add(page_size);
        }
        KeyCode::PageDown => {
            app.scroll = app.scroll.saturating_sub(page_size);
            if app.scroll == 0 {
                app.jump_to_bottom();
            }
        }
        _ => return false,
    }
    true
}

/// Handle Emacs-style input editing shortcuts. Returns true if key was handled.
pub(super) fn handle_input_editing(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    if handle_cursor_motion(app, key) {
        return true;
    }
    match (key.code, key.modifiers) {
        (KeyCode::Char('a'), KeyModifiers::CONTROL) => {
            app.cursor = 0;
            app.clear_input_selection();
        }
        (KeyCode::Char('e'), KeyModifiers::CONTROL) => {
            app.cursor = app.input.chars().count();
            app.clear_input_selection();
        }
        (KeyCode::Char('w'), KeyModifiers::CONTROL) => app.input_delete_word(),
        (KeyCode::Char('u'), KeyModifiers::CONTROL) => app.input_clear_to_start(),
        (KeyCode::Char(c), KeyModifiers::NONE | KeyModifiers::SHIFT) => app.input_insert(c),
        (KeyCode::Backspace, _) => app.input_backspace(),
        (KeyCode::Delete, _) => app.input_delete_forward(),
        _ => return false,
    }
    true
}

fn handle_cursor_motion(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    let selecting = key.modifiers.contains(KeyModifiers::SHIFT);
    match key.code {
        KeyCode::Left => app.input_move_left(selecting),
        KeyCode::Right => app.input_move_right(selecting),
        KeyCode::Home => app.input_move_line_start(selecting),
        KeyCode::End => app.input_move_line_end(selecting),
        _ => return false,
    }
    true
}

pub(super) fn handle_ctrl_c(app: &mut App) {
    if app.bg_tasks.general_rx.is_some() && app.cancel_background() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.background_cancelled", app.lang()).to_string(),
        });
        return;
    }

    if let Some(last) = app.last_ctrl_c
        && last.elapsed() < std::time::Duration::from_secs(2)
    {
        return;
    }
    app.last_ctrl_c = Some(std::time::Instant::now());
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: i18n::t("msg.ctrl_c_hint", app.lang()).to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifted_enter_inserts_newline_even_with_extra_modifier_bits() {
        let key = crossterm::event::KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::SHIFT | KeyModifiers::CONTROL,
        );

        assert!(enter_inserts_newline(key));
    }

    #[test]
    fn plain_enter_does_not_insert_newline() {
        let key = crossterm::event::KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);

        assert!(!enter_inserts_newline(key));
    }

    #[test]
    fn ctrl_number_keys_select_workspace_tabs() {
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('1'),
                KeyModifiers::CONTROL
            )),
            Some(SidePanelTab::Activity)
        );
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('2'),
                KeyModifiers::CONTROL
            )),
            Some(SidePanelTab::Files)
        );
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('3'),
                KeyModifiers::CONTROL
            )),
            Some(SidePanelTab::Checks)
        );
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('4'),
                KeyModifiers::CONTROL
            )),
            Some(SidePanelTab::Context)
        );
    }

    #[test]
    fn ctrl_number_keys_work_with_extra_modifier_bits() {
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('1'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(SidePanelTab::Activity)
        );
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('!'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(SidePanelTab::Activity)
        );
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('@'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            )),
            Some(SidePanelTab::Files)
        );
    }

    #[test]
    fn alt_number_workspace_tabs_still_work() {
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('1'),
                KeyModifiers::ALT
            )),
            Some(SidePanelTab::Activity)
        );
    }

    #[test]
    fn plain_number_keys_do_not_select_workspace_tabs() {
        assert_eq!(
            workspace_tab_shortcut(crossterm::event::KeyEvent::new(
                KeyCode::Char('1'),
                KeyModifiers::NONE
            )),
            None
        );
    }
}
