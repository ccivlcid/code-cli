//! Right-side developer workspace panel.
//!
//! Composition root for the side panel. Owns the two public render entry
//! points; the per-tab content, header, status, widgets, and i18n live in
//! sibling modules so each file stays under the project's length budget.

mod graph_context;
mod header;
mod i18n;
mod status;
mod tabs;
mod text;
mod widgets;

use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
    },
};

use crate::{App, SidePanelTab, clr};

use self::status::WorkspaceHealth;

const HEADER_ROWS: u16 = 3;

pub(crate) fn render_side_panel(f: &mut Frame, app: &App, area: Rect) {
    // Always reset the click targets each frame; the renderers below set them
    // when (and only when) the corresponding widgets are actually drawn.
    app.side_panel_scrollbar.set(None);
    app.activity_body_area.set(None);
    app.activity_timeline_start.set(None);
    app.activity_timeline_len.set(0);
    app.activity_retry_line.set(None);
    if area.width == 0 || area.height == 0 {
        return;
    }
    let width = area.width.saturating_sub(2) as usize;
    let mut body_lines = body_lines_for_tab(app, width);
    let max_scroll = compute_max_scroll(area.height, body_lines.len());
    let scroll = app.workspace.side_panel_scroll.min(max_scroll);
    let text_width = body_text_width(width, max_scroll);
    if text_width != width {
        body_lines = body_lines_for_tab(app, text_width);
    }

    let health = status::workspace_health(app);
    let block = build_outer_block(app, &health, scroll, max_scroll);
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    // 1. Header at top.
    let header_lines = header::header_lines(app, width);
    let header_height = inner.height.min(header_lines.len() as u16);
    if header_height > 0 {
        let header_area = Rect {
            height: header_height,
            ..inner
        };
        let visible_header = header_lines
            .into_iter()
            .take(header_height as usize)
            .collect::<Vec<_>>();
        f.render_widget(Paragraph::new(visible_header), header_area);
    }

    // 2. Body fills the full space below the header. The pet is rendered as a
    //    compact bottom-border affordance later, so it no longer steals rows
    //    from scrollable Activity content.
    let body_avail = inner.height.saturating_sub(header_height);
    let body_y = inner.y.saturating_add(header_height);
    if body_avail > 0 {
        let body_area = Rect {
            y: body_y,
            height: body_avail,
            ..inner
        };
        render_body(f, body_lines, body_area, scroll, max_scroll);
        if max_scroll > 0 {
            // Cache the scrollbar hit area so the mouse handler can map clicks
            // and drags on the thumb to a scroll position. Mirrors what the
            // Scrollbar widget actually drew on `body_area`.
            app.side_panel_scrollbar.set(Some(body_area));
            app.side_panel_scrollbar_max.set(max_scroll);
        }
        // Publish the body rect for the Activity tab so the mouse handler
        // can translate a click row -> activity item. Other tabs leave
        // `activity_body_area` cleared (set to `None` at the top of this
        // function) so a click in a non-Activity tab won't be misread.
        if app.workspace.active_tab == SidePanelTab::Activity {
            app.activity_body_area.set(Some(body_area));
        }
    }
}

fn compute_max_scroll(area_height: u16, body_len: usize) -> u16 {
    let body_height = side_panel_body_height(area_height);
    body_len
        .saturating_sub(body_height as usize)
        .min(u16::MAX as usize) as u16
}

fn side_panel_body_height(area_height: u16) -> u16 {
    let inner_height = area_height.saturating_sub(2);
    let header_height = inner_height.min(HEADER_ROWS);
    inner_height.saturating_sub(header_height)
}

fn body_lines_for_tab(app: &App, width: usize) -> Vec<Line<'static>> {
    match app.workspace.active_tab {
        SidePanelTab::Activity => tabs::activity_lines(app, width),
        SidePanelTab::Files => tabs::file_lines(app, width),
        SidePanelTab::Checks => tabs::check_lines(app, width),
        SidePanelTab::Context => tabs::context_lines(app, width),
    }
}

fn body_text_width(inner_width: usize, max_scroll: u16) -> usize {
    if max_scroll > 0 {
        inner_width.saturating_sub(1)
    } else {
        inner_width
    }
}

fn build_outer_block(
    app: &App,
    health: &WorkspaceHealth,
    scroll: u16,
    max_scroll: u16,
) -> Block<'static> {
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(status::status_style(health.status))
        .title(Span::styled(
            format!(" {}  Ctrl+B ", i18n::ws_t(app, "workspace")),
            Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    if max_scroll > 0 {
        block = block.title_bottom(Span::styled(
            format!(
                " {} {}/{} ",
                i18n::ws_t(app, "scroll"),
                scroll + 1,
                max_scroll + 1
            ),
            Style::default().fg(clr().dim),
        ));
    }
    block
}

fn render_body(
    f: &mut Frame,
    body_lines: Vec<Line<'static>>,
    body_area: Rect,
    scroll: u16,
    max_scroll: u16,
) {
    let body_len = body_lines.len();
    let paragraph_area = if max_scroll > 0 && body_area.width > 1 {
        Rect {
            width: body_area.width - 1,
            ..body_area
        }
    } else {
        body_area
    };
    f.render_widget(
        Paragraph::new(body_lines).scroll((scroll, 0)),
        paragraph_area,
    );
    if max_scroll > 0 {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("|"))
            .thumb_symbol("#")
            .track_style(Style::default().fg(Color::Rgb(64, 64, 64)))
            .thumb_style(Style::default().fg(clr().accent));
        let mut scrollbar_state = ScrollbarState::new(body_len)
            .position(scroll as usize)
            .viewport_content_length(body_area.height as usize);
        f.render_stateful_widget(scrollbar, body_area, &mut scrollbar_state);
    }
}

pub(crate) fn render_collapsed_workspace_rail(f: &mut Frame, app: &App, area: Rect) {
    // The collapsed rail never draws a scrollbar; clear any stale cache so a
    // click in the rail column does not get treated as a scrollbar drag.
    app.side_panel_scrollbar.set(None);
    if area.width < 8 || area.height < 4 {
        return;
    }
    let x = area.right().saturating_sub(3);
    let rail = Rect {
        x,
        y: area.y,
        width: 3,
        height: area.height.saturating_sub(1),
    };
    let style = Style::default()
        .fg(clr().accent)
        .bg(Color::Rgb(24, 24, 24))
        .add_modifier(Modifier::BOLD);
    for y in rail.y..rail.bottom() {
        if let Some(cell) = f.buffer_mut().cell_mut((rail.x + 1, y)) {
            cell.set_symbol("\u{2502}")
                .set_style(Style::default().fg(clr().border));
        }
    }
    let label = collapsed_rail_label(app);
    for (idx, ch) in label.chars().enumerate() {
        let y = rail.y + 1 + idx as u16;
        if y >= rail.bottom() {
            break;
        }
        if let Some(cell) = f.buffer_mut().cell_mut((rail.x + 1, y)) {
            cell.set_symbol(&ch.to_string()).set_style(style);
        }
    }
}

fn collapsed_rail_label(app: &App) -> &'static str {
    if app.workspace.last_error.is_some() {
        "ERR<"
    } else if app.is_streaming || app.active_tool.is_some() {
        "RUN<"
    } else {
        "WS<"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_scroll_uses_visible_body_height() {
        assert_eq!(compute_max_scroll(0, 10), 10);
        assert_eq!(compute_max_scroll(5, 10), 10);
        // area=12 -> inner=10, header=3, body=7 -> max_scroll = 10-7 = 3
        assert_eq!(compute_max_scroll(12, 10), 3);
        assert_eq!(compute_max_scroll(20, 10), 0);
    }

    #[test]
    fn max_scroll_ignores_prompt_pet_affordance() {
        assert_eq!(compute_max_scroll(20, 10), 0);
        assert_eq!(compute_max_scroll(12, 10), 3);
    }

    #[test]
    fn body_height_accounts_for_border_and_header() {
        // Pet disabled: body = inner_height - header_height.
        assert_eq!(side_panel_body_height(4), 0);
        assert_eq!(side_panel_body_height(6), 1);
        assert_eq!(side_panel_body_height(12), 7);
    }

    #[test]
    fn body_height_does_not_reserve_pet_rows() {
        assert_eq!(side_panel_body_height(12), 7);
        assert_eq!(side_panel_body_height(6), 1);
        assert_eq!(side_panel_body_height(30), 25);
    }

    #[test]
    fn body_text_reserves_scrollbar_column_only_when_scrollable() {
        assert_eq!(body_text_width(40, 0), 40);
        assert_eq!(body_text_width(40, 1), 39);
        assert_eq!(body_text_width(0, 1), 0);
    }
}
