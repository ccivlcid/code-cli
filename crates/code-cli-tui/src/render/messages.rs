//! Conversation history rendering.
//!
//! Three layers cooperate to keep the per-frame cost low even when the
//! transcript runs into thousands of lines:
//!
//! - [`cache`] turns each `App.messages` entry into a styled `Vec<Line>`
//!   exactly once, plus parallel vectors mapping each row back to a tool id
//!   or file-change target for click handling.
//! - [`heights`] caches per-line wrapped heights so the renderer can locate
//!   the visible window without re-running `Paragraph::line_count` on every
//!   line every frame.
//! - [`window`] slices the conceptual flat sequence
//!   `(render_cache.lines ++ streaming_stable ++ streaming_tail)` to the rows the
//!   viewport actually needs, then publishes click-target rectangles back
//!   to the `App` for the mouse handler.
//!
//! `render_messages` here is the orchestrator: it builds the live tail,
//! collects heights, picks the window, and hands a single `Paragraph` to
//! ratatui.

use ratatui::{
    Frame,
    layout::Rect,
    text::Text,
    widgets::{Clear, Paragraph, Wrap},
};

use crate::App;
use crate::render::streaming::build_streaming_tail;

mod cache;
mod heights;
mod window;

pub(crate) use cache::update_msg_cache;
pub(crate) use heights::{
    ensure_streaming_stable_heights, rendered_line_height, rendered_lines_height,
};

pub(crate) fn render_messages(f: &mut Frame, app: &App, area: Rect) {
    // Reset every cell in the messages area before re-rendering this
    // frame's Paragraph. ratatui's diff renderer only writes cells
    // that the widget content actively touches, so when the streaming
    // tail or input box shrinks between frames the rows the previous
    // frame occupied keep showing stale content (duplicate "Waiting
    // for first response..." lines, doubled assistant turns the
    // moment streaming completes). Paragraph renders top-anchored
    // into `area`, so this Clear keeps the welcome banner / logo at
    // the top while erasing residue below.
    f.render_widget(Clear, area);
    // Source ranges (flat line indices):
    //   [0, cached_lines_end)              -> app.render_cache.lines (per-message cached)
    //   [cached_lines_end, stable_end)     -> app.streaming_cache.stable_lines (live turn stable prefix)
    //   [stable_end, total)                -> streaming_tail (suffix + cursor/tool indicator)
    //
    // The tail is the only freshly built source per frame; everything else
    // is sliced into the visible window without cloning offscreen lines.
    let mut streaming_tail = Vec::new();
    if app.is_streaming {
        build_streaming_tail(app, &mut streaming_tail);
    }

    let line_heights = heights::collect_line_heights(app, &streaming_tail, area.width);
    let total_lines = line_heights.iter().copied().sum::<u32>();

    let max_scroll = total_lines.saturating_sub(area.height as u32);
    let scroll_offset = if app.auto_scroll {
        max_scroll
    } else {
        max_scroll.saturating_sub(app.scroll)
    };

    let (start, end, inner_scroll) =
        window::window_range(&line_heights, area.height, scroll_offset);
    let window_lines = window::collect_window_lines(
        &app.render_cache.lines,
        &app.streaming_cache.stable_lines,
        &streaming_tail,
        app.is_streaming,
        start,
        end,
    );
    let window_tool_ids = window::collect_window_tool_ids(
        &app.render_cache.tool_ids,
        app.streaming_cache.stable_lines.len(),
        streaming_tail.len(),
        app.is_streaming,
        start,
        end,
    );
    let window_change_targets = window::collect_window_change_targets(
        &app.render_cache.change_targets,
        app.streaming_cache.stable_lines.len(),
        streaming_tail.len(),
        app.is_streaming,
        start,
        end,
    );
    window::publish_message_tool_targets(
        app,
        area,
        &window_tool_ids,
        line_heights.get(start..end).unwrap_or(&[]),
        inner_scroll,
    );
    window::publish_message_change_targets(
        app,
        area,
        &window_change_targets,
        line_heights.get(start..end).unwrap_or(&[]),
        inner_scroll,
    );

    let widget = Paragraph::new(Text::from(window_lines))
        .wrap(Wrap { trim: false })
        .scroll((inner_scroll, 0));
    f.render_widget(widget, area);
    window::render_scrollbar(f, area, total_lines, scroll_offset);
    // Publish scrollbar geometry to the App so the mouse handler can hit-
    // test the track and translate drag rows back into `app.scroll`. We
    // only publish when there is actually a scrollbar drawn — `app.scroll`
    // is meaningless if total content fits in one screen.
    if total_lines > area.height as u32 {
        app.messages_scrollbar_track.set(Some(area));
        app.messages_scrollbar_max
            .set(total_lines.saturating_sub(area.height as u32));
    } else {
        app.messages_scrollbar_track.set(None);
        app.messages_scrollbar_max.set(0);
    }
}
