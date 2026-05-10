//! Mouse handling and clipboard integration (drag-to-select + OSC 52 copy).
//!
//! `handle_mouse_event` is the single entry from the event loop. It runs
//! every frame's worth of mouse events through:
//!
//! - [`activity`] / [`side_panel`] / [`scrollbar`] / [`clipboard`] —
//!   surface-specific handlers.
//! - inline helpers below for overlay forwarding, message hit-testing,
//!   the desktop pet, and selection bookkeeping.

use super::Term;
use crate::{App, ChangesViewerMode, SYM_BULLET, TextSelection, Toast, layout_areas};
use anyhow::Result;
use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::layout::Rect;

mod activity;
mod clipboard;
mod scrollbar;
mod side_panel;

pub(super) use clipboard::copy_to_clipboard;

use clipboard::copy_selection_to_clipboard;
use scrollbar::{
    messages_scrollbar_drag, messages_scrollbar_press, scrollbar_drag, scrollbar_press,
};
use side_panel::{handle_side_panel_click, scroll_side_panel_at};

pub(super) fn handle_mouse_event(
    app: &mut App,
    mouse: crossterm::event::MouseEvent,
    terminal: &mut Term,
) -> Result<bool> {
    let size = terminal.size()?;
    let root = Rect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    };
    let areas = layout_areas(app, root);
    let messages_area = areas.messages;

    if handle_overlay_mouse_event(app, &mouse) {
        return Ok(true);
    }

    match mouse.kind {
        MouseEventKind::ScrollUp => {
            if scroll_side_panel_at(app, mouse, areas.side_panel, false) {
                return Ok(true);
            }
            app.auto_scroll = false;
            app.scroll = app.scroll.saturating_add(3);
        }
        MouseEventKind::ScrollDown => {
            if scroll_side_panel_at(app, mouse, areas.side_panel, true) {
                return Ok(true);
            }
            app.scroll = app.scroll.saturating_sub(3);
            if app.scroll <= 1 {
                app.jump_to_bottom();
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            // Scrollbar press has to win over the side-panel catch-all click
            // handler, otherwise `handle_side_panel_click` swallows the event
            // and the thumb never moves.
            if scrollbar_press(app, mouse) {
                return Ok(true);
            }
            if messages_scrollbar_press(app, mouse) {
                return Ok(true);
            }
            if handle_pet_click(app, mouse.column, mouse.row) {
                return Ok(true);
            }
            if handle_side_panel_click(app, mouse, root, areas.side_panel) {
                return Ok(true);
            }
            // Pill / drag-scroll handling first; only start a selection if
            // the click landed inside the messages area.
            handle_mouse_left_click(app, mouse, messages_area);
            if contains(messages_area, mouse.column, mouse.row) {
                app.selection = Some(TextSelection {
                    start_row: mouse.row,
                    start_col: mouse.column,
                    end_row: mouse.row,
                    end_col: mouse.column,
                });
            }
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if app.side_panel_scroll_drag {
                scrollbar_drag(app, mouse.row);
                return Ok(true);
            }
            if app.messages_scroll_drag {
                messages_scrollbar_drag(app, mouse.row);
                return Ok(true);
            }
            update_selection_endpoint(app, mouse.column, mouse.row, messages_area);
        }
        MouseEventKind::Moved => {
            if app.side_panel_scroll_drag {
                scrollbar_drag(app, mouse.row);
                return Ok(true);
            }
            if app.messages_scroll_drag {
                messages_scrollbar_drag(app, mouse.row);
                return Ok(true);
            }
            // Some Windows terminal paths do not emit every Drag event while
            // the button is held. If a selection is active, treat move events
            // as selection updates until the button-up event arrives.
            update_selection_endpoint(app, mouse.column, mouse.row, messages_area);
        }
        MouseEventKind::Up(MouseButton::Left) => {
            if app.side_panel_scroll_drag {
                app.side_panel_scroll_drag = false;
                return Ok(true);
            }
            if app.messages_scroll_drag {
                app.messages_scroll_drag = false;
                return Ok(true);
            }
            app.drag_last_y = None;
            update_selection_endpoint(app, mouse.column, mouse.row, messages_area);
            let click_row = mouse.row;
            let click_col = mouse.column;
            if let Some(sel) = app.selection.take() {
                if sel.has_extent() {
                    match copy_selection_to_clipboard(&sel, app, messages_area) {
                        Some(Ok(count)) => {
                            app.toast = Some(Toast::new(
                                format!("copied {} chars to clipboard", count),
                                std::time::Duration::from_secs(3),
                            ));
                        }
                        Some(Err(e)) => {
                            app.toast = Some(Toast::new(
                                format!("copy failed: {}", e),
                                std::time::Duration::from_secs(4),
                            ));
                        }
                        None => {}
                    }
                } else {
                    let clicked_message = contains(messages_area, click_col, click_row);
                    if clicked_message
                        && (open_message_tool_detail_at(app, click_row)
                            || open_message_change_detail_at(app, click_row))
                    {
                        return Ok(true);
                    }
                    if clicked_message && row_is_tool_call_line(app, click_row, messages_area) {
                        // Single click on a tool-call line (no drag) toggles the
                        // global tools-collapsed flag, mirroring Ctrl+O. Drag
                        // selection still works because we only fire when the
                        // click did NOT extend into a selection.
                        app.tools_collapsed = !app.tools_collapsed;
                        app.render_cache.lines.clear();
                        let label = if app.tools_collapsed {
                            "tools collapsed"
                        } else {
                            "tools expanded"
                        };
                        app.toast = Some(Toast::new(
                            label.to_string(),
                            std::time::Duration::from_secs(2),
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    Ok(true)
}

fn open_message_change_detail_at(app: &mut App, row: u16) -> bool {
    let target = {
        let targets = app.message_change_targets.borrow();
        targets
            .iter()
            .find(|target| row >= target.row_start && row < target.row_end)
            .cloned()
    };
    let Some(target) = target else {
        return false;
    };
    if app.open_changes_viewer_for(&target.path, &target.op) {
        app.toast = Some(Toast::new(
            "opened change diff".to_string(),
            std::time::Duration::from_secs(2),
        ));
    } else {
        app.toast = Some(Toast::new(
            "Change journal entry not found".to_string(),
            std::time::Duration::from_secs(2),
        ));
    }
    true
}

fn open_message_tool_detail_at(app: &mut App, row: u16) -> bool {
    let tool_use_id = {
        let targets = app.message_tool_targets.borrow();
        targets
            .iter()
            .find(|target| row >= target.row_start && row < target.row_end)
            .map(|target| target.tool_use_id.clone())
    };
    let Some(tool_use_id) = tool_use_id else {
        return false;
    };
    if app.open_tool_output_viewer_for(&tool_use_id) {
        app.toast = Some(Toast::new(
            "opened tool output".to_string(),
            std::time::Duration::from_secs(2),
        ));
        return true;
    }
    app.toast = Some(Toast::new(
        "Tool output is not ready yet".to_string(),
        std::time::Duration::from_secs(2),
    ));
    true
}

fn handle_overlay_mouse_event(app: &mut App, mouse: &crossterm::event::MouseEvent) -> bool {
    if let Some(viewer) = &mut app.overlays.tool_output_viewer {
        match mouse.kind {
            MouseEventKind::ScrollUp => viewer.scroll = viewer.scroll.saturating_sub(3),
            MouseEventKind::ScrollDown => viewer.scroll = viewer.scroll.saturating_add(3),
            _ => {}
        }
        return true;
    }
    if let Some(viewer) = &mut app.overlays.changes_viewer {
        if matches!(viewer.mode, ChangesViewerMode::Detail) {
            match mouse.kind {
                MouseEventKind::ScrollUp => viewer.scroll = viewer.scroll.saturating_sub(3),
                MouseEventKind::ScrollDown => viewer.scroll = viewer.scroll.saturating_add(3),
                _ => {}
            }
        }
        return true;
    }

    app.pending_permission.is_some()
        || app.overlays.help_visible
        || app.overlays.skills_help_visible
        || app.overlays.picker.is_some()
        || app.overlays.mcp_ui.is_some()
        || app.history_search.is_some()
        || app.conversation_search.is_some()
        || app.menu_visible
}

fn update_selection_endpoint(app: &mut App, col: u16, row: u16, messages_area: Rect) {
    let Some(sel) = &mut app.selection else {
        return;
    };
    // Clamp drag to messages area so selection highlight never bleeds into
    // the input box, status bar, or workspace panel.
    sel.end_row = row
        .max(messages_area.y)
        .min(messages_area.bottom().saturating_sub(1));
    sel.end_col = col.max(messages_area.x).min(messages_area.right());
}

pub(super) fn contains(area: Rect, col: u16, row: u16) -> bool {
    col >= area.x && col < area.right() && row >= area.y && row < area.bottom()
}

fn handle_pet_click(app: &mut App, col: u16, row: u16) -> bool {
    let Some(pet_rect) = app.pet_click_area.get() else {
        return false;
    };
    if !contains(pet_rect, col, row) {
        return false;
    }
    app.pet_loved_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
    app.render_cache.lines.clear();
    true
}

/// Read the cached frame buffer to decide whether `row` (already known to
/// be inside `messages_area`) belongs to a tool-call line. Tool-call lines
/// always start with the bullet glyph stored in `SYM_BULLET` (one of `●`
/// or `⏺` depending on platform), preceded only by whitespace. Returns
/// false when the buffer is missing (selection toggling is off in that
/// case anyway because we have nothing to read from).
fn row_is_tool_call_line(app: &App, row: u16, messages_area: Rect) -> bool {
    let Some(buf) = app.last_frame_buffer.as_ref() else {
        return false;
    };
    let area = buf.area();
    if row < area.y || row >= area.y + area.height {
        return false;
    }
    let scan_left = messages_area.x.max(area.x);
    let scan_right = messages_area.right().min(area.x.saturating_add(area.width));
    if scan_left >= scan_right {
        return false;
    }
    for col in scan_left..scan_right {
        let Some(cell) = buf.cell((col, row)) else {
            continue;
        };
        let symbol = cell.symbol();
        if symbol == SYM_BULLET {
            return true;
        }
        // The bullet is the first non-whitespace glyph on a tool line, so
        // the moment we see anything else we can stop scanning. This keeps
        // mid-line bullets (e.g. inside a quoted assistant message) from
        // being mistaken for tool-call rows.
        if !symbol.trim().is_empty() {
            return false;
        }
    }
    false
}

fn handle_mouse_left_click(
    app: &mut App,
    mouse: crossterm::event::MouseEvent,
    messages_area: Rect,
) {
    let row = mouse.row;
    if !app.auto_scroll && app.scroll > 0 {
        let pill_top = messages_area.bottom().saturating_sub(3);
        if contains(messages_area, mouse.column, row) && row >= pill_top {
            app.jump_to_bottom();
            return;
        }
    }
    if !contains(messages_area, mouse.column, row) {
        return;
    }
    app.drag_last_y = Some(row);
}
