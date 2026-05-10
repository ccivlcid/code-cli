//! Tiny string/number formatters shared across stream handlers. Kept private
//! to the `stream` module so they don't leak into the rest of the TUI as a
//! grab-bag of utilities.

pub(super) fn line_count(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count().max(1)
    }
}

pub(super) fn truncate_chars(text: &str, max: usize) -> String {
    let mut short = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max {
            short.push_str("...");
            return short;
        }
        short.push(ch);
    }
    short
}

pub(super) fn format_line_delta(added: usize, removed: usize) -> String {
    match (added, removed) {
        (0, 0) => String::new(),
        (added, 0) => format!("+{added}"),
        (0, removed) => format!("-{removed}"),
        (added, removed) => format!("+{added} -{removed}"),
    }
}

pub(super) fn first_content_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| truncate_chars(line, 110))
}

/// 1234 → "1.2k", 56789 → "56.8k"
pub(super) fn format_token_count(tokens: u32) -> String {
    if tokens < 1000 {
        format!("{}", tokens)
    } else {
        format!("{:.1}k", tokens as f64 / 1000.0)
    }
}
