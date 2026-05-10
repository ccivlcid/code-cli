//! Width-aware text helpers shared by side-panel widgets.
//!
//! All helpers are pure: no `App` access, no theme lookups. They handle the
//! tricky bit of mixing CJK (double-width) and ASCII characters when fitting
//! strings into a fixed cell budget.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(super) fn fit_text(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    if width <= 3 {
        return ".".repeat(width);
    }

    let mut out = String::new();
    let mut used = 3;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width > width {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    format!("{out}...")
}

pub(super) fn truncate_left(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    if width <= 3 {
        return ".".repeat(width);
    }

    let mut out = String::new();
    let mut used = 3;
    for ch in text.chars().rev() {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width > width {
            break;
        }
        out.insert(0, ch);
        used += ch_width;
    }
    format!("...{out}")
}

pub(super) fn truncate_command(command: &str, width: usize) -> String {
    let command = command.trim();
    if command.starts_with("cargo ")
        || command.starts_with("npm ")
        || command.starts_with("pnpm ")
        || command.starts_with("yarn ")
        || command.starts_with("pytest")
    {
        fit_text(command, width)
    } else {
        fit_text(&format!("$ {command}"), width)
    }
}

pub(super) fn pad_right(text: &str, width: usize) -> String {
    let text_width = UnicodeWidthStr::width(text);
    if text_width >= width {
        return text.to_string();
    }
    format!("{}{}", text, " ".repeat(width - text_width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers_respect_double_width_characters() {
        assert!(UnicodeWidthStr::width(fit_text("작업공간", 4).as_str()) <= 4);
        assert_eq!(UnicodeWidthStr::width(pad_right("OK", 5).as_str()), 5);
    }
}
