//! Scrollbar press + drag for the side panel and the messages pane.
//!
//! Both surfaces share the same row-to-position math (clamp the row to the
//! cached track rect, map `[0, height-1]` linearly onto `[0, max_scroll]`).
//! The messages-pane scroll counts UP from the bottom (`app.scroll == 0` is
//! pinned to the latest line) so its drag function inverts the mapping.

use crate::App;

/// Hit-test a left-button press against the cached side-panel scrollbar
/// rectangle. On a hit, jump the scroll to the clicked row and arm drag
/// tracking so subsequent `Drag`/`Moved` events keep updating the position.
pub(super) fn scrollbar_press(app: &mut App, mouse: crossterm::event::MouseEvent) -> bool {
    let Some(area) = app.side_panel_scrollbar.get() else {
        return false;
    };
    let scrollbar_col = area.right().saturating_sub(1);
    if mouse.column != scrollbar_col {
        return false;
    }
    if mouse.row < area.y || mouse.row >= area.bottom() {
        return false;
    }
    app.side_panel_scroll_drag = true;
    scrollbar_drag(app, mouse.row);
    true
}

/// Map a row inside the cached scrollbar rect to an absolute scroll offset
/// and apply it. The row is clamped to the rect, so a drag that wanders off
/// the column or above/below the panel still produces a sensible position.
pub(super) fn scrollbar_drag(app: &mut App, row: u16) {
    let Some(area) = app.side_panel_scrollbar.get() else {
        return;
    };
    let max_scroll = app.side_panel_scrollbar_max.get();
    if max_scroll == 0 || area.height == 0 {
        return;
    }
    let bottom = area.bottom().saturating_sub(1);
    let clamped_row = row.clamp(area.y, bottom);
    let row_offset = clamped_row.saturating_sub(area.y) as u32;
    let span = (area.height as u32).saturating_sub(1);
    let scroll = if span == 0 {
        0
    } else {
        ((row_offset * max_scroll as u32) / span).min(max_scroll as u32) as u16
    };
    app.workspace.set_side_panel_scroll(scroll);
}

/// Hit-test a left-button press against the cached messages-area scrollbar
/// column. The track lives at `area.right() - 1` and uses `app.scroll`,
/// which counts lines from the bottom (0 = pinned to bottom). On a hit we
/// arm `messages_scroll_drag` so subsequent `Drag`/`Moved` events keep
/// updating the position even if the cursor wanders off the column.
pub(super) fn messages_scrollbar_press(app: &mut App, mouse: crossterm::event::MouseEvent) -> bool {
    let Some(area) = app.messages_scrollbar_track.get() else {
        return false;
    };
    let scrollbar_col = area.right().saturating_sub(1);
    if mouse.column != scrollbar_col {
        return false;
    }
    if mouse.row < area.y || mouse.row >= area.bottom() {
        return false;
    }
    app.messages_scroll_drag = true;
    app.auto_scroll = false;
    messages_scrollbar_drag(app, mouse.row);
    true
}

/// Map a row inside the cached messages-scrollbar rect to an absolute
/// scroll position and apply it to `app.scroll`. The chat history scrolls
/// upward from the bottom (`app.scroll == 0` is the most recent line),
/// which is the inverse of `scroll_offset` in `render::messages` — so the
/// formula here is `scroll = max - mapped_offset` rather than the direct
/// mapping the side-panel scrollbar uses.
pub(super) fn messages_scrollbar_drag(app: &mut App, row: u16) {
    let Some(area) = app.messages_scrollbar_track.get() else {
        return;
    };
    let max_scroll = app.messages_scrollbar_max.get();
    if max_scroll == 0 || area.height == 0 {
        return;
    }
    let bottom = area.bottom().saturating_sub(1);
    let clamped_row = row.clamp(area.y, bottom);
    let row_offset = clamped_row.saturating_sub(area.y) as u32;
    let span = (area.height as u32).saturating_sub(1);
    let mapped_offset = if span == 0 {
        0
    } else {
        ((row_offset as u64 * max_scroll as u64) / span as u64).min(max_scroll as u64) as u32
    };
    let new_scroll = max_scroll.saturating_sub(mapped_offset);
    app.scroll = new_scroll;
    if new_scroll == 0 {
        // Snap back to "follow new content" behaviour when the user lands
        // exactly at the bottom — matches how the wheel-scroll path treats
        // `app.scroll <= 1`.
        app.jump_to_bottom();
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    /// Pure helper that mirrors `scrollbar_drag`'s row→scroll math without
    /// touching `App`. Lets us pin the linear interpolation contract:
    /// top row → 0, bottom row → max_scroll, midpoints scale proportionally.
    fn row_to_scroll(area: Rect, max_scroll: u16, row: u16) -> u16 {
        if max_scroll == 0 || area.height == 0 {
            return 0;
        }
        let bottom = area.bottom().saturating_sub(1);
        let clamped = row.clamp(area.y, bottom);
        let row_offset = clamped.saturating_sub(area.y) as u32;
        let span = (area.height as u32).saturating_sub(1);
        if span == 0 {
            return 0;
        }
        ((row_offset * max_scroll as u32) / span).min(max_scroll as u32) as u16
    }

    #[test]
    fn scrollbar_drag_maps_track_extremes_to_zero_and_max() {
        let area = Rect::new(80, 4, 1, 11); // 11 rows tall scrollbar track
        // Top of the track lands at scroll 0; bottom lands at max_scroll.
        assert_eq!(row_to_scroll(area, 50, 4), 0);
        assert_eq!(row_to_scroll(area, 50, 14), 50);
        // Middle row lands roughly halfway through the content.
        assert_eq!(row_to_scroll(area, 50, 9), 25);
    }

    #[test]
    fn scrollbar_drag_clamps_rows_outside_track() {
        let area = Rect::new(80, 4, 1, 11);
        // Above the track snaps to 0; below the track snaps to max_scroll.
        // Without the clamp a drag that wandered off the panel would either
        // wrap (u16 underflow) or land somewhere arbitrary.
        assert_eq!(row_to_scroll(area, 50, 0), 0);
        assert_eq!(row_to_scroll(area, 50, 200), 50);
    }

    #[test]
    fn scrollbar_drag_with_single_row_or_no_scroll_returns_zero() {
        // height == 1: span is 0, dividing would panic; we collapse to 0.
        let single = Rect::new(80, 4, 1, 1);
        assert_eq!(row_to_scroll(single, 50, 4), 0);

        // max_scroll == 0: there is no scrollable content, ignore drag.
        let area = Rect::new(80, 4, 1, 11);
        assert_eq!(row_to_scroll(area, 0, 14), 0);
    }
}
