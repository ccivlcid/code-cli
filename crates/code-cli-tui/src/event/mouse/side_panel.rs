//! Side-panel click and wheel handling.
//!
//! The panel owns a header row (collapse arrow + tab strip) and a body
//! area below. Clicks here resolve to: collapse the panel, switch tabs,
//! retry sub-agents, open an activity detail, or expand the panel from
//! the right edge when it's hidden.

use crate::{App, SidePanelTab, Toast};
use ratatui::layout::Rect;

use super::activity::{try_open_activity_detail, try_retry_activity_subagents};
use super::contains;

pub(super) fn handle_side_panel_click(
    app: &mut App,
    mouse: crossterm::event::MouseEvent,
    root: Rect,
    side_panel: Option<Rect>,
) -> bool {
    if let Some(panel) = side_panel {
        if !contains(panel, mouse.column, mouse.row) {
            return false;
        }
        if mouse.column == panel.x {
            app.workspace.side_panel_visible = false;
            app.render_cache.lines.clear();
            app.toast = Some(Toast::new(
                "workspace collapsed".to_string(),
                std::time::Duration::from_secs(2),
            ));
            return true;
        }
        if mouse.row == panel.y + 1
            && let Some(tab) = tab_from_column(
                mouse.column.saturating_sub(panel.x + 1),
                panel.width.saturating_sub(2),
            )
        {
            app.workspace.set_tab(tab);
            return true;
        }
        // The retry affordance in the sub-agent card is an actionable row:
        // clicking it runs the same path as `/retry-subagents`.
        if try_retry_activity_subagents(app, mouse) {
            return true;
        }
        // Clicks on a row inside the Activity tab's timeline open the
        // tool-output viewer focused on the matching record (matched by
        // `tool_use_id`, no name-based heuristic). Anything outside the
        // timeline rows or without a paired tool-output record short-
        // circuits silently — the click is still consumed by the side
        // panel block above.
        if try_open_activity_detail(app, mouse) {
            return true;
        }
        return true;
    }

    if !app.workspace.side_panel_visible
        && root.width >= 90
        && mouse.column >= root.right().saturating_sub(3)
        && mouse.row < root.bottom().saturating_sub(1)
    {
        app.workspace.side_panel_visible = true;
        app.render_cache.lines.clear();
        app.toast = Some(Toast::new(
            "workspace expanded".to_string(),
            std::time::Duration::from_secs(2),
        ));
        return true;
    }

    false
}

pub(super) fn scroll_side_panel_at(
    app: &mut App,
    mouse: crossterm::event::MouseEvent,
    side_panel: Option<Rect>,
    down: bool,
) -> bool {
    let Some(panel) = side_panel else {
        return false;
    };
    if !contains(panel, mouse.column, mouse.row) {
        return false;
    }
    if down {
        app.workspace.scroll_side_panel_down(3);
    } else {
        app.workspace.scroll_side_panel_up(3);
    }
    true
}

fn tab_from_column(relative_col: u16, width: u16) -> Option<SidePanelTab> {
    if width == 0 || relative_col >= width {
        return None;
    }
    let idx = (relative_col as usize * SidePanelTab::ALL.len()) / width as usize;
    SidePanelTab::ALL.get(idx).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_tab_hit_testing_scales_to_panel_width() {
        assert_eq!(tab_from_column(0, 40), Some(SidePanelTab::Activity));
        assert_eq!(tab_from_column(10, 40), Some(SidePanelTab::Files));
        assert_eq!(tab_from_column(20, 40), Some(SidePanelTab::Checks));
        assert_eq!(tab_from_column(30, 40), Some(SidePanelTab::Context));
        assert_eq!(tab_from_column(40, 40), None);
    }
}
