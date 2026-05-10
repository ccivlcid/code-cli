use ratatui::layout::Rect;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(super) fn centered_rect(parent: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: parent.x + (parent.width.saturating_sub(width)) / 2,
        y: parent.y + (parent.height.saturating_sub(height)) / 2,
        width,
        height,
    }
}

pub(super) fn fit_line(text: &str, max_width: usize) -> String {
    let text = text.replace('\n', " ");
    if text.width() <= max_width {
        return text;
    }
    if max_width == 0 {
        return String::new();
    }
    if max_width <= 1 {
        return "\u{2026}".to_string();
    }
    let mut out = String::new();
    let mut used = 1;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width > max_width {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_line_respects_display_width() {
        assert!(fit_line("wide text check", 6).width() <= 6);
        assert!(fit_line("검증 결과 확인", 6).width() <= 6);
    }
}
