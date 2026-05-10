//! Key handling for the `/changes` overlay.
//!
//! List mode: ↑/↓ to select, Enter to open the diff, Esc/q to close.
//! Detail mode: ↑/↓/PageUp/PageDown/Home/End to scroll, ←/→ to walk between
//! files, Esc/q to return to the list.

use crate::{App, ChangesViewerMode, detail_line_count};
use crossterm::event::{KeyCode, KeyEvent};

pub(crate) fn handle_key_changes_viewer(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &app.overlays.changes_viewer else {
        return;
    };
    match viewer.mode {
        ChangesViewerMode::List => handle_list(app, key),
        ChangesViewerMode::Detail => handle_detail(app, key),
    }
}

fn handle_list(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &mut app.overlays.changes_viewer else {
        return;
    };
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.overlays.changes_viewer = None,
        KeyCode::Up => {
            if viewer.selected > 0 {
                viewer.selected -= 1;
            }
        }
        KeyCode::Down => {
            if viewer.selected + 1 < viewer.records.len() {
                viewer.selected += 1;
            }
        }
        KeyCode::PageUp => {
            viewer.selected = viewer.selected.saturating_sub(10);
        }
        KeyCode::PageDown => {
            viewer.selected = (viewer.selected + 10).min(viewer.records.len().saturating_sub(1));
        }
        KeyCode::Home => viewer.selected = 0,
        KeyCode::End => viewer.selected = viewer.records.len().saturating_sub(1),
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
            if !viewer.records.is_empty() {
                viewer.mode = ChangesViewerMode::Detail;
                viewer.scroll = 0;
            }
        }
        _ => {}
    }
}

fn handle_detail(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &mut app.overlays.changes_viewer else {
        return;
    };
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('h') => {
            viewer.mode = ChangesViewerMode::List;
            viewer.scroll = 0;
        }
        KeyCode::Up => {
            viewer.scroll = viewer.scroll.saturating_sub(1);
        }
        KeyCode::Down => {
            viewer.scroll = clamped_scroll(viewer.scroll.saturating_add(1), viewer);
        }
        KeyCode::PageUp => {
            viewer.scroll = viewer.scroll.saturating_sub(12);
        }
        KeyCode::PageDown => {
            viewer.scroll = clamped_scroll(viewer.scroll.saturating_add(12), viewer);
        }
        KeyCode::Home => viewer.scroll = 0,
        KeyCode::End => viewer.scroll = clamped_scroll(u16::MAX, viewer),
        KeyCode::Left => {
            if viewer.selected > 0 {
                viewer.selected -= 1;
                viewer.scroll = 0;
            }
        }
        KeyCode::Right => {
            if viewer.selected + 1 < viewer.records.len() {
                viewer.selected += 1;
                viewer.scroll = 0;
            }
        }
        _ => {}
    }
}

fn clamped_scroll(target: u16, viewer: &crate::ChangesViewer) -> u16 {
    let Some(record) = viewer.records.get(viewer.selected) else {
        return 0;
    };
    // The renderer caps at 110 columns; use that as the diff width budget so
    // the scroll cap matches what the user actually sees.
    let total = detail_line_count(record, 110);
    if total <= 1 {
        return 0;
    }
    let cap = (total - 1).min(u16::MAX as usize) as u16;
    target.min(cap)
}
