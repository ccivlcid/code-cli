//! Width-aware line wrap and height accounting for the messages pane.
//!
//! Replaces ratatui 0.29's `Paragraph::wrap` for the conversation surface.
//! That wrap algorithm inserts a visible separator cell between adjacent wide
//! CJK glyphs (it splits at every word boundary, and Hangul has no spaces, so
//! every syllable becomes its own "word"), surfacing as `"분 석"` instead of
//! `"분석"`. We hard-break at the display-cell boundary instead, which is
//! correct for both ASCII and CJK and predictable across ratatui versions.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

/// Hard-break a styled `Line` at `width` display cells, preserving span
/// styling across the break.
pub(crate) fn wrap_line_to_width(line: Line<'static>, width: u16) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![line];
    }
    let width = width as usize;
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut current_spans: Vec<Span<'static>> = Vec::new();
    let mut current_width: usize = 0;
    for span in line.spans {
        let style = span.style;
        let mut buf = String::new();
        for ch in span.content.chars() {
            let ch_w = UnicodeWidthChar::width(ch).unwrap_or(0);
            if ch_w > 0 && current_width + ch_w > width && current_width > 0 {
                if !buf.is_empty() {
                    current_spans.push(Span::styled(std::mem::take(&mut buf), style));
                }
                out.push(Line::from(std::mem::take(&mut current_spans)));
                current_width = 0;
            }
            buf.push(ch);
            current_width += ch_w;
        }
        if !buf.is_empty() {
            current_spans.push(Span::styled(buf, style));
        }
    }
    if !current_spans.is_empty() {
        out.push(Line::from(current_spans));
    }
    if out.is_empty() {
        out.push(Line::from(""));
    }
    out
}

/// Count how many visual rows a `Line` occupies under the same hard-break
/// rule as `wrap_line_to_width`. Pure counter — no allocation, hot-path safe.
pub(crate) fn rendered_line_height(line: &Line<'_>, width: u16) -> u32 {
    if width == 0 {
        return 1;
    }
    let width = width as usize;
    let mut current_width: usize = 0;
    let mut count: u32 = 1;
    for span in &line.spans {
        for ch in span.content.chars() {
            let ch_w = UnicodeWidthChar::width(ch).unwrap_or(0);
            if ch_w > 0 && current_width + ch_w > width && current_width > 0 {
                count = count.saturating_add(1);
                current_width = 0;
            }
            current_width += ch_w;
        }
    }
    count
}

/// After a `Paragraph::render`, mark each cell that follows a wide-glyph
/// (East Asian Wide) cell as "no-op" so the terminal backend skips emitting
/// it. ratatui leaves the continuation cell as the default `" "`, which on
/// terminals/fonts that lack proper East Asian Wide handling shows as a
/// visible space (the famous `"분 석"` instead of `"분석"`). On terminals
/// that *do* handle wide chars, the wide glyph already fills both cells, so
/// suppressing the continuation emit is a no-op for them. Net effect:
/// strictly fewer artifacts, never more.
pub(crate) fn clear_wide_continuations(buf: &mut Buffer, area: Rect) {
    if area.width < 2 {
        return;
    }
    for y in area.y..area.y.saturating_add(area.height) {
        let mut x = area.x;
        let end_x = area.x.saturating_add(area.width);
        while x + 1 < end_x {
            let symbol = buf[(x, y)].symbol().to_string();
            let is_wide = symbol
                .chars()
                .next()
                .and_then(UnicodeWidthChar::width)
                .unwrap_or(0)
                == 2;
            if is_wide {
                // ratatui's Buffer treats an empty symbol as a continuation
                // cell that the backend's diff layer skips entirely.
                buf[(x + 1, y)].set_symbol("");
                x += 2;
            } else {
                x += 1;
            }
        }
    }
}

/// Sum `rendered_line_height` across multiple lines.
pub(crate) fn rendered_lines_height(lines: &[Line<'_>], width: u16) -> u32 {
    lines.iter().fold(0u32, |acc, line| {
        acc.saturating_add(rendered_line_height(line, width))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_line_to_width_preserves_cjk_run_under_budget() {
        let line = Line::from(vec![
            Span::raw("  "),
            Span::raw("\u{25CB} "),
            Span::raw("Plan: 분석 작업 시작합니다"),
        ]);
        let wrapped = wrap_line_to_width(line, 80);
        assert_eq!(wrapped.len(), 1, "short CJK line should not wrap");
        let combined: String = wrapped[0]
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect();
        assert!(combined.contains("분석 작업 시작합니다"));
        assert!(!combined.contains("분 석"));
    }

    #[test]
    fn wrap_line_to_width_breaks_at_cell_boundary_for_long_cjk() {
        // 6 syllables × 2 cells = 12 cells; width=8 forces a break.
        let text = "분석분석분석".to_string();
        let line = Line::from(text.clone());
        let wrapped = wrap_line_to_width(line, 8);
        assert!(
            wrapped.len() >= 2,
            "12-cell CJK string must wrap at width 8"
        );
        let total: String = wrapped
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect();
        assert_eq!(total, text, "wrap must not drop any characters");
    }

    #[test]
    fn rendered_line_height_returns_one_for_zero_width() {
        let line = Line::from("anything");
        assert_eq!(rendered_line_height(&line, 0), 1);
    }

    #[test]
    fn rendered_line_height_matches_wrap_count() {
        let line = Line::from("분석분석분석");
        assert_eq!(
            rendered_line_height(&line, 8) as usize,
            wrap_line_to_width(line.clone(), 8).len()
        );
    }

    #[test]
    fn clear_wide_continuations_blanks_cells_after_hangul() {
        // After ratatui paints "분", the continuation cell is " " (default).
        // We rewrite it to "" so the backend's diff skips emitting a literal
        // space — which is what surfaces as "분 " on EAW-blind terminals.
        use ratatui::widgets::{Paragraph, Widget};

        let area = Rect::new(0, 0, 10, 1);
        let mut buf = Buffer::empty(area);
        Paragraph::new(Line::from("분석")).render(area, &mut buf);

        // Pre-condition: ratatui painted continuation cells as " ".
        assert_eq!(buf[(0, 0)].symbol(), "분");
        assert_eq!(buf[(1, 0)].symbol(), " ", "ratatui default continuation");
        assert_eq!(buf[(2, 0)].symbol(), "석");
        assert_eq!(buf[(3, 0)].symbol(), " ", "ratatui default continuation");

        clear_wide_continuations(&mut buf, area);

        assert_eq!(buf[(0, 0)].symbol(), "분", "wide cell preserved");
        assert_eq!(
            buf[(1, 0)].symbol(),
            "",
            "continuation cell after 분 must be blanked"
        );
        assert_eq!(buf[(2, 0)].symbol(), "석", "wide cell preserved");
        assert_eq!(
            buf[(3, 0)].symbol(),
            "",
            "continuation cell after 석 must be blanked"
        );
    }

    #[test]
    fn clear_wide_continuations_leaves_ascii_alone() {
        use ratatui::widgets::{Paragraph, Widget};

        let area = Rect::new(0, 0, 10, 1);
        let mut buf = Buffer::empty(area);
        Paragraph::new(Line::from("hi there")).render(area, &mut buf);

        clear_wide_continuations(&mut buf, area);

        // ASCII has no continuation cells, so nothing should be blanked.
        assert_eq!(buf[(0, 0)].symbol(), "h");
        assert_eq!(buf[(1, 0)].symbol(), "i");
        assert_eq!(buf[(2, 0)].symbol(), " ");
        assert_eq!(buf[(3, 0)].symbol(), "t");
    }

    #[test]
    fn clear_wide_continuations_handles_wide_at_last_column() {
        // Wide char at the last column has no continuation cell to clear —
        // must not panic or read out of bounds.
        use ratatui::widgets::{Paragraph, Widget};

        let area = Rect::new(0, 0, 2, 1);
        let mut buf = Buffer::empty(area);
        Paragraph::new(Line::from("분")).render(area, &mut buf);

        clear_wide_continuations(&mut buf, area);
        // Just verify no panic; cell state is implementation-defined here.
    }
}
