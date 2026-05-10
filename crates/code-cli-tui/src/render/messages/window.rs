//! Visible-window slicing + scrollbar rendering.
//!
//! `render_messages` flattens three line sources (`msg_cache`,
//! `streaming_stable_lines`, `streaming_tail`) into a logical sequence and
//! materialises only the portion the viewport actually needs. Offscreen
//! lines are never cloned, so smooth scrolling on large transcripts stays
//! cheap.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::Line,
};

use crate::{App, MessageChangeTarget, MessageToolTarget, clr};

/// Walk per-line heights to locate the [start, end) flat-index window that
/// covers `area_height` rows starting at `scroll_offset`, plus the residual
/// inner scroll within the first windowed line.
pub(super) fn window_range(
    line_heights: &[u32],
    area_height: u16,
    scroll_offset: u32,
) -> (usize, usize, u16) {
    let mut skipped = 0u32;
    let mut start = 0usize;
    while let Some(&line_height) = line_heights.get(start) {
        if skipped.saturating_add(line_height) > scroll_offset {
            break;
        }
        skipped = skipped.saturating_add(line_height);
        start += 1;
    }

    let inner_scroll = scroll_offset.saturating_sub(skipped).min(u16::MAX as u32) as u16;
    let needed = area_height as u32 + inner_scroll as u32 + 2;
    let mut covered = 0u32;
    let mut end = start;
    while let Some(&line_height) = line_heights.get(end) {
        if covered >= needed {
            break;
        }
        covered = covered.saturating_add(line_height);
        end += 1;
    }
    (start, end, inner_scroll)
}

/// Materialize only the visible `[start, end)` slice of the conceptual flat
/// line sequence (msg_cache ++ streaming_stable_lines ++ streaming_tail).
pub(super) fn collect_window_lines(
    msg_cache: &[Vec<Line<'static>>],
    streaming_stable: &[Line<'static>],
    streaming_tail: &[Line<'static>],
    is_streaming: bool,
    start: usize,
    end: usize,
) -> Vec<Line<'static>> {
    let cached_lines_end: usize = msg_cache.iter().map(Vec::len).sum();
    let stable_streaming_end = cached_lines_end
        + if is_streaming {
            streaming_stable.len()
        } else {
            0
        };
    let mut window = Vec::with_capacity(end.saturating_sub(start));

    let mut offset = 0usize;
    for cached in msg_cache {
        let msg_start = offset;
        let msg_end = offset + cached.len();
        offset = msg_end;
        if msg_end <= start {
            continue;
        }
        if msg_start >= end {
            break;
        }
        let lo = start.saturating_sub(msg_start);
        let hi = (end - msg_start).min(cached.len());
        if hi > lo {
            window.extend(cached[lo..hi].iter().cloned());
        }
    }

    if is_streaming && end > cached_lines_end && stable_streaming_end > cached_lines_end {
        let lo = start
            .saturating_sub(cached_lines_end)
            .min(streaming_stable.len());
        let hi = end
            .saturating_sub(cached_lines_end)
            .min(streaming_stable.len());
        if hi > lo {
            window.extend(streaming_stable[lo..hi].iter().cloned());
        }
    }

    if end > stable_streaming_end {
        let lo = start
            .saturating_sub(stable_streaming_end)
            .min(streaming_tail.len());
        let hi = (end - stable_streaming_end).min(streaming_tail.len());
        if hi > lo {
            window.extend(streaming_tail[lo..hi].iter().cloned());
        }
    }

    window
}

pub(super) fn collect_window_tool_ids(
    msg_cache_tool_ids: &[Vec<Option<String>>],
    streaming_stable_len: usize,
    streaming_tail_len: usize,
    is_streaming: bool,
    start: usize,
    end: usize,
) -> Vec<Option<String>> {
    let cached_lines_end: usize = msg_cache_tool_ids.iter().map(Vec::len).sum();
    let stable_streaming_end = cached_lines_end
        + if is_streaming {
            streaming_stable_len
        } else {
            0
        };
    let mut window = Vec::with_capacity(end.saturating_sub(start));

    let mut offset = 0usize;
    for cached in msg_cache_tool_ids {
        let msg_start = offset;
        let msg_end = offset + cached.len();
        offset = msg_end;
        if msg_end <= start {
            continue;
        }
        if msg_start >= end {
            break;
        }
        let lo = start.saturating_sub(msg_start);
        let hi = (end - msg_start).min(cached.len());
        if hi > lo {
            window.extend(cached[lo..hi].iter().cloned());
        }
    }

    if is_streaming && end > cached_lines_end && stable_streaming_end > cached_lines_end {
        let lo = start
            .saturating_sub(cached_lines_end)
            .min(streaming_stable_len);
        let hi = end
            .saturating_sub(cached_lines_end)
            .min(streaming_stable_len);
        window.extend(std::iter::repeat_n(None, hi.saturating_sub(lo)));
    }

    if end > stable_streaming_end {
        let lo = start
            .saturating_sub(stable_streaming_end)
            .min(streaming_tail_len);
        let hi = (end - stable_streaming_end).min(streaming_tail_len);
        window.extend(std::iter::repeat_n(None, hi.saturating_sub(lo)));
    }

    window
}

pub(super) fn collect_window_change_targets(
    msg_cache_change_targets: &[Vec<Option<MessageChangeTarget>>],
    streaming_stable_len: usize,
    streaming_tail_len: usize,
    is_streaming: bool,
    start: usize,
    end: usize,
) -> Vec<Option<MessageChangeTarget>> {
    let cached_lines_end: usize = msg_cache_change_targets.iter().map(Vec::len).sum();
    let stable_streaming_end = cached_lines_end
        + if is_streaming {
            streaming_stable_len
        } else {
            0
        };
    let mut window = Vec::with_capacity(end.saturating_sub(start));

    let mut offset = 0usize;
    for cached in msg_cache_change_targets {
        let msg_start = offset;
        let msg_end = offset + cached.len();
        offset = msg_end;
        if msg_end <= start {
            continue;
        }
        if msg_start >= end {
            break;
        }
        let lo = start.saturating_sub(msg_start);
        let hi = (end - msg_start).min(cached.len());
        if hi > lo {
            window.extend(cached[lo..hi].iter().cloned());
        }
    }

    if is_streaming && end > cached_lines_end && stable_streaming_end > cached_lines_end {
        let lo = start
            .saturating_sub(cached_lines_end)
            .min(streaming_stable_len);
        let hi = end
            .saturating_sub(cached_lines_end)
            .min(streaming_stable_len);
        window.extend(std::iter::repeat_n(None, hi.saturating_sub(lo)));
    }

    if end > stable_streaming_end {
        let lo = start
            .saturating_sub(stable_streaming_end)
            .min(streaming_tail_len);
        let hi = (end - stable_streaming_end).min(streaming_tail_len);
        window.extend(std::iter::repeat_n(None, hi.saturating_sub(lo)));
    }

    window
}

pub(super) fn publish_message_change_targets(
    app: &App,
    area: Rect,
    change_targets: &[Option<MessageChangeTarget>],
    heights: &[u32],
    inner_scroll: u16,
) {
    let mut targets = app.message_change_targets.borrow_mut();
    targets.clear();
    let mut top = area.y as i32 - inner_scroll as i32;
    let area_top = area.y as i32;
    let area_bottom = area.bottom() as i32;
    for (target, height) in change_targets.iter().zip(heights.iter().copied()) {
        let bottom = top + height as i32;
        if let Some(target) = target
            && bottom > area_top
            && top < area_bottom
        {
            targets.push(MessageChangeTarget {
                row_start: top.max(area_top) as u16,
                row_end: bottom.min(area_bottom) as u16,
                path: target.path.clone(),
                op: target.op.clone(),
            });
        }
        top = bottom;
        if top >= area_bottom {
            break;
        }
    }
}

pub(super) fn publish_message_tool_targets(
    app: &App,
    area: Rect,
    tool_ids: &[Option<String>],
    heights: &[u32],
    inner_scroll: u16,
) {
    let mut targets = app.message_tool_targets.borrow_mut();
    targets.clear();
    let mut top = area.y as i32 - inner_scroll as i32;
    let area_top = area.y as i32;
    let area_bottom = area.bottom() as i32;
    for (tool_id, height) in tool_ids.iter().zip(heights.iter().copied()) {
        let bottom = top + height as i32;
        if let Some(tool_use_id) = tool_id
            && bottom > area_top
            && top < area_bottom
        {
            targets.push(MessageToolTarget {
                row_start: top.max(area_top) as u16,
                row_end: bottom.min(area_bottom) as u16,
                tool_use_id: tool_use_id.clone(),
            });
        }
        top = bottom;
        if top >= area_bottom {
            break;
        }
    }
}

pub(super) fn render_scrollbar(f: &mut Frame, area: Rect, total_lines: u32, scroll_offset: u32) {
    if area.width == 0 || area.height < 2 || total_lines <= area.height as u32 {
        return;
    }
    let x = area.right().saturating_sub(1);
    let track_style = Style::default().fg(Color::Rgb(55, 55, 55));
    let thumb_style = Style::default().fg(clr().border);
    for y in area.y..area.bottom() {
        if let Some(cell) = f.buffer_mut().cell_mut((x, y)) {
            cell.set_symbol("\u{2502}").set_style(track_style);
        }
    }

    let visible = area.height as u32;
    let thumb_height = ((visible * visible) / total_lines).clamp(1, visible) as u16;
    let max_scroll = total_lines.saturating_sub(visible);
    let travel = area.height.saturating_sub(thumb_height);
    let thumb_top = if max_scroll == 0 {
        0
    } else {
        ((scroll_offset.min(max_scroll) as u64 * travel as u64) / max_scroll as u64) as u16
    };

    for y in area.y + thumb_top..area.y + thumb_top + thumb_height {
        if let Some(cell) = f.buffer_mut().cell_mut((x, y)) {
            cell.set_symbol("\u{2588}").set_style(thumb_style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_with_text(text: &str) -> Line<'static> {
        Line::from(text.to_string())
    }

    fn texts_of(lines: &[Line<'static>]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|s| s.content.to_string())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn window_range_picks_visible_slice() {
        let heights = vec![1u32, 1, 1, 1, 1];
        let (start, end, inner) = window_range(&heights, 2, 1);
        assert_eq!(inner, 0);
        assert_eq!(start, 1);
        assert_eq!(end, 5);

        let (start_top, _, _) = window_range(&heights, 2, 0);
        assert_eq!(start_top, 0);
    }

    #[test]
    fn window_range_records_inner_scroll_into_tall_line() {
        let heights = vec![4u32, 1, 1];
        let (start, _end, inner) = window_range(&heights, 2, 2);
        assert_eq!(start, 0);
        assert_eq!(inner, 2);
    }

    #[test]
    fn collect_window_lines_slices_across_all_three_sources() {
        let msg_cache = vec![
            vec![line_with_text("m0"), line_with_text("m1")],
            vec![line_with_text("m2"), line_with_text("m3")],
        ];
        let streaming_stable = vec![line_with_text("s0"), line_with_text("s1")];
        let streaming_tail = vec![line_with_text("t0"), line_with_text("t1")];

        let window =
            collect_window_lines(&msg_cache, &streaming_stable, &streaming_tail, true, 3, 7);
        assert_eq!(texts_of(&window), vec!["m3", "s0", "s1", "t0"]);
    }

    #[test]
    fn collect_window_lines_skips_streaming_when_not_active() {
        let msg_cache = vec![vec![
            line_with_text("a"),
            line_with_text("b"),
            line_with_text("c"),
        ]];
        let streaming_stable: Vec<Line<'static>> = vec![line_with_text("ignored")];
        let streaming_tail: Vec<Line<'static>> = Vec::new();
        let window =
            collect_window_lines(&msg_cache, &streaming_stable, &streaming_tail, false, 0, 3);
        assert_eq!(texts_of(&window), vec!["a", "b", "c"]);
    }

    #[test]
    fn collect_window_lines_handles_empty_window() {
        let msg_cache: Vec<Vec<Line<'static>>> =
            vec![vec![line_with_text("x"), line_with_text("y")]];
        let empty: Vec<Line<'static>> = Vec::new();
        let window = collect_window_lines(&msg_cache, &empty, &empty, false, 5, 5);
        assert!(window.is_empty());
    }

    #[test]
    fn collect_window_tool_ids_slices_like_rendered_lines() {
        let msg_ids = vec![
            vec![None, Some("tool-1".to_string())],
            vec![None, Some("tool-2".to_string())],
        ];

        let ids = collect_window_tool_ids(&msg_ids, 2, 1, true, 1, 6);

        assert_eq!(
            ids,
            vec![
                Some("tool-1".to_string()),
                None,
                Some("tool-2".to_string()),
                None,
                None,
            ]
        );
    }

    #[test]
    fn collect_window_change_targets_slices_like_rendered_lines() {
        let target = MessageChangeTarget {
            row_start: 0,
            row_end: 0,
            path: "src/main.rs".to_string(),
            op: "edit".to_string(),
        };
        let msg_targets = vec![vec![None, Some(target.clone()), None]];

        let targets = collect_window_change_targets(&msg_targets, 1, 1, true, 1, 5);

        assert_eq!(targets, vec![Some(target), None, None, None]);
    }
}
