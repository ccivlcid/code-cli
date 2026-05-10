//! Per-line wrapped-height caching.
//!
//! Wrapping is style-agnostic, so heights are computed from a plain-text
//! concatenation of each line's spans. A thread-local scratch buffer keeps
//! the height pass allocation-free even when hundreds of lines are walked
//! per frame.

use ratatui::{
    text::Line,
    widgets::{Paragraph, Wrap},
};

use crate::App;

/// Height in visual rows for a single rendered line at `width`.
pub(crate) fn rendered_line_height(line: &Line<'_>, width: u16) -> u32 {
    if width == 0 {
        return 1;
    }
    let plain = SCRATCH_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        buf.clear();
        for span in &line.spans {
            buf.push_str(&span.content);
        }
        Paragraph::new(buf.as_str())
            .wrap(Wrap { trim: false })
            .line_count(width)
    });
    plain.max(1).min(u32::MAX as usize) as u32
}

thread_local! {
    static SCRATCH_BUF: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Sum of wrapped heights for every line in the slice. Saturating to avoid
/// wraparound on pathologically large content.
pub(crate) fn rendered_lines_height(lines: &[Line<'_>], width: u16) -> u32 {
    lines.iter().fold(0u32, |acc, line| {
        acc.saturating_add(rendered_line_height(line, width))
    })
}

/// Sync `streaming_cache.stable_line_heights` with `streaming_cache.stable_lines` for the
/// current pane width. Drops the entire cache on width change, otherwise
/// extends incrementally for newly committed stable lines and truncates if
/// the stream was reset (turn_complete / disconnect / cancel).
pub(crate) fn ensure_streaming_stable_heights(app: &mut App, area_width: u16) {
    sync_height_cache(
        &app.streaming_cache.stable_lines,
        &mut app.streaming_cache.stable_line_heights,
        &mut app.streaming_cache.stable_heights_width,
        area_width,
    );
}

pub(super) fn sync_height_cache(
    lines: &[Line<'static>],
    heights: &mut Vec<u32>,
    cached_width: &mut u16,
    area_width: u16,
) {
    if *cached_width != area_width {
        heights.clear();
        *cached_width = area_width;
    }
    let cached = heights.len();
    let total = lines.len();
    if cached > total {
        // Stream reset cleared `lines` but the heights cache wasn't pruned
        // (defensive — clear sites should have wiped both).
        heights.truncate(total);
    } else if cached < total {
        for line in &lines[cached..] {
            heights.push(rendered_line_height(line, area_width));
        }
    }
}

/// Build the per-line wrapped-height vector for the messages pane, reusing
/// `app.render_cache.line_heights` for cached message lines and only computing
/// fresh `Paragraph::line_count` calls for the live streaming lines.
pub(super) fn collect_line_heights(
    app: &App,
    streaming_tail: &[Line<'_>],
    area_width: u16,
) -> Vec<u32> {
    let cached_lines_end: usize = app.render_cache.lines.iter().map(Vec::len).sum();
    let cache_usable = app.render_cache.width == area_width
        && app.render_cache.line_heights.len() == app.render_cache.lines.len()
        && app
            .render_cache
            .line_heights
            .iter()
            .map(Vec::len)
            .sum::<usize>()
            == cached_lines_end;
    let stable_streaming_len = if app.is_streaming {
        app.streaming_cache.stable_lines.len()
    } else {
        0
    };
    let mut heights =
        Vec::with_capacity(cached_lines_end + stable_streaming_len + streaming_tail.len());
    if cache_usable {
        for cached_heights in &app.render_cache.line_heights {
            heights.extend_from_slice(cached_heights);
        }
    } else {
        for cached_lines in &app.render_cache.lines {
            for line in cached_lines {
                heights.push(rendered_line_height(line, area_width));
            }
        }
    }
    if app.is_streaming {
        let stable_cache_usable = app.streaming_cache.stable_heights_width == area_width
            && app.streaming_cache.stable_line_heights.len()
                == app.streaming_cache.stable_lines.len();
        if stable_cache_usable {
            heights.extend_from_slice(&app.streaming_cache.stable_line_heights);
        } else {
            for line in &app.streaming_cache.stable_lines {
                heights.push(rendered_line_height(line, area_width));
            }
        }
    }
    for line in streaming_tail {
        heights.push(rendered_line_height(line, area_width));
    }
    heights
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clr;
    use ratatui::{
        style::Style,
        text::{Line, Span},
    };

    #[test]
    fn rendered_line_height_matches_styled_vs_plain() {
        let plain = Line::from("hello world ".repeat(20));
        let styled = Line::from(vec![
            Span::styled("hello world ".repeat(10), Style::default().fg(clr().text)),
            Span::styled("hello world ".repeat(10), Style::default().fg(clr().dim)),
        ]);
        assert_eq!(
            rendered_line_height(&plain, 40),
            rendered_line_height(&styled, 40)
        );
    }

    #[test]
    fn rendered_line_height_returns_one_for_zero_width() {
        let line = Line::from("anything");
        assert_eq!(rendered_line_height(&line, 0), 1);
    }
}
