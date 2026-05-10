//! Activity-tab click handling: open detail, retry sub-agents.
//!
//! Activity items render newest-first in the timeline. The hit-test
//! converts a screen row to a 0-based line index inside the body area,
//! then walks back from the end of `activity_items` so the on-screen
//! ordering matches the storage indexing.

use crate::{App, Toast};
use ratatui::layout::Rect;

use super::contains;

/// Translate a click inside the Activity tab's body into the matching
/// activity-item index, then open the tool-output viewer for that item.
/// Returns `true` only when a click row landed on a real timeline item
/// AND that item had a paired tool-output record. Clicks above the
/// timeline section, on the empty placeholder, or on an activity that
/// never produced a tool record (permission events, info markers) are
/// reported as `false` so the caller can keep the click classified as
/// "panel internal" without firing the viewer.
pub(super) fn try_open_activity_detail(app: &mut App, mouse: crossterm::event::MouseEvent) -> bool {
    let Some(clicked_line) = activity_body_line_at(app, mouse) else {
        return false;
    };
    let Some(timeline_start) = app.activity_timeline_start.get() else {
        return false;
    };
    // Translate absolute click row → line index inside `body_lines`.
    if clicked_line < timeline_start {
        return false;
    }
    let from_top = clicked_line - timeline_start;
    let visible_timeline_len = app.activity_timeline_len.get();
    let total = app.workspace.activity_items.len();
    if total == 0 || from_top >= visible_timeline_len {
        return false;
    }
    // Items render newest-first, so `idx 0` on screen maps to the last
    // entry in `activity_items`. Subtract from the end to recover the
    // original storage index.
    let item_index = total - 1 - from_top;
    let tool_use_id = app
        .workspace
        .activity_items
        .get(item_index)
        .and_then(|item| item.tool_use_id.clone());
    let Some(tool_use_id) = tool_use_id else {
        // Activity item exists but is not tied to a tool call (permission
        // request, plain info, etc.) — there is no detail surface for it.
        app.toast = Some(Toast::new(
            "No detail recorded for this entry".to_string(),
            std::time::Duration::from_secs(2),
        ));
        return true;
    };
    if !app.open_tool_output_viewer_for(&tool_use_id) {
        app.toast = Some(Toast::new(
            "Tool output already pruned".to_string(),
            std::time::Duration::from_secs(2),
        ));
    }
    true
}

pub(super) fn try_retry_activity_subagents(
    app: &mut App,
    mouse: crossterm::event::MouseEvent,
) -> bool {
    let Some(clicked_line) = activity_body_line_at(app, mouse) else {
        return false;
    };
    if Some(clicked_line) != app.activity_retry_line.get() {
        return false;
    }
    crate::commands::retry_failed_subagents(app);
    app.toast = Some(Toast::new(
        "retry requested".to_string(),
        std::time::Duration::from_secs(2),
    ));
    true
}

fn activity_body_line_at(app: &App, mouse: crossterm::event::MouseEvent) -> Option<usize> {
    let body_area = app.activity_body_area.get()?;
    activity_body_line(
        mouse.column,
        mouse.row,
        body_area,
        app.workspace.side_panel_scroll,
    )
}

fn activity_body_line(col: u16, row: u16, body_area: Rect, scroll: u16) -> Option<usize> {
    if !contains(body_area, col, row) {
        return None;
    }
    let row_offset = row.saturating_sub(body_area.y) as usize;
    Some(row_offset + scroll as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_body_line_accounts_for_panel_scroll() {
        let body = Rect::new(100, 5, 30, 10);

        assert_eq!(activity_body_line(105, 7, body, 4), Some(6));
        assert_eq!(activity_body_line(99, 7, body, 4), None);
        assert_eq!(activity_body_line(105, 15, body, 4), None);
    }
}
