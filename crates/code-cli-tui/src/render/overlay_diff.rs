//! Diff preview rendering for the Edit/Write permission overlay.
//!
//! Builds a list of `ratatui::Line`s with red/green/dim styling. Capped to a
//! display budget so the overlay stays readable; long diffs trail with a
//! "… N more lines …" footer.

use crate::clr;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use similar::{ChangeTag, TextDiff};
use unicode_width::UnicodeWidthChar;

/// Maximum visible diff lines (excluding the header). Anything beyond this
/// is summarised with a trailing "… N more lines …" notice.
pub(crate) const MAX_DIFF_LINES: usize = 30;

/// Build a header + body for an Edit-style diff. Header is the `Modify {path}`
/// line; the body is a unified diff using `similar::TextDiff`. The returned
/// vector is ready to be inserted into the permission overlay (each line is
/// pre-styled with the supplied background color).
pub(crate) fn render_edit_diff(
    file_path: &str,
    old: &str,
    new: &str,
    width: u16,
    bg: Color,
) -> Vec<Line<'static>> {
    let header = diff_header("Modify", file_path, width, bg);
    let body = unified_diff_lines(old, new, width, bg);
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(header);
    out.extend(body);
    out
}

/// Build a header + body for a Write-style diff. When `is_overwrite` is true
/// the body shows a unified diff against `previous_contents`. Otherwise the
/// body shows the new content as all-green creation lines.
pub(crate) fn render_write_diff(
    file_path: &str,
    contents: &str,
    previous_contents: &str,
    is_overwrite: bool,
    width: u16,
    bg: Color,
) -> Vec<Line<'static>> {
    let (action, body) = if is_overwrite {
        (
            "Overwrite",
            unified_diff_lines(previous_contents, contents, width, bg),
        )
    } else {
        ("Create", create_lines(contents, width, bg))
    };
    let header = diff_header(action, file_path, width, bg);
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(header);
    out.extend(body);
    out
}

fn diff_header(action: &str, file_path: &str, width: u16, bg: Color) -> Line<'static> {
    let max_w = (width as usize).saturating_sub(4);
    let raw = format!("{} {}", action, file_path);
    let text = fit_to_width(&raw, max_w);
    Line::from(Span::styled(
        format!("  {}", text),
        Style::default().fg(clr().text).bg(bg),
    ))
}

/// Render the body of a unified diff. Truncates to `MAX_DIFF_LINES` and
/// appends a `… N more lines …` notice when oversize.
fn unified_diff_lines(old: &str, new: &str, width: u16, bg: Color) -> Vec<Line<'static>> {
    let max_w = (width as usize).saturating_sub(4);
    let diff = TextDiff::from_lines(old, new);

    let mut all: Vec<(ChangeTag, String)> = Vec::new();
    for change in diff.iter_all_changes() {
        let value = change.value();
        let trimmed = value.strip_suffix('\n').unwrap_or(value);
        all.push((change.tag(), trimmed.to_string()));
    }

    let total = all.len();
    let visible: Vec<&(ChangeTag, String)> = all.iter().take(MAX_DIFF_LINES).collect();
    let mut out: Vec<Line<'static>> = Vec::with_capacity(visible.len() + 1);
    for (tag, line) in &visible {
        let prefix = match tag {
            ChangeTag::Delete => "- ",
            ChangeTag::Insert => "+ ",
            ChangeTag::Equal => "  ",
        };
        let body = fit_to_width(line, max_w.saturating_sub(prefix.len()));
        let style = match tag {
            ChangeTag::Delete => Style::default().fg(clr().error).bg(bg),
            ChangeTag::Insert => Style::default().fg(clr().success).bg(bg),
            ChangeTag::Equal => Style::default().fg(clr().dim).bg(bg),
        };
        out.push(Line::from(Span::styled(
            format!("  {}{}", prefix, body),
            style,
        )));
    }
    if total > visible.len() {
        let remaining = total - visible.len();
        out.push(Line::from(Span::styled(
            format!("  \u{2026} {} more lines \u{2026}", remaining),
            Style::default().fg(clr().dim).bg(bg),
        )));
    }
    out
}

/// Render the body for a "create new file" preview: every line gets a `+ `
/// prefix and the success color. Truncated to `MAX_DIFF_LINES`.
fn create_lines(contents: &str, width: u16, bg: Color) -> Vec<Line<'static>> {
    let max_w = (width as usize).saturating_sub(4);
    let lines: Vec<&str> = contents.lines().collect();
    let total = lines.len();
    let visible: Vec<&&str> = lines.iter().take(MAX_DIFF_LINES).collect();
    let mut out: Vec<Line<'static>> = Vec::with_capacity(visible.len() + 1);
    for line in &visible {
        let body = fit_to_width(line, max_w.saturating_sub(2));
        out.push(Line::from(Span::styled(
            format!("  + {}", body),
            Style::default().fg(clr().success).bg(bg),
        )));
    }
    if total > visible.len() {
        let remaining = total - visible.len();
        out.push(Line::from(Span::styled(
            format!("  \u{2026} {} more lines \u{2026}", remaining),
            Style::default().fg(clr().dim).bg(bg),
        )));
    }
    out
}

/// Truncate `text` to fit within `max_width` display columns, appending an
/// ellipsis when truncated. Honors East-Asian double-width characters.
fn fit_to_width(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if text.is_ascii() && text.len() <= max_width {
        return text.to_string();
    }
    let mut total = 0usize;
    for ch in text.chars() {
        total += UnicodeWidthChar::width(ch).unwrap_or(0);
        if total > max_width {
            break;
        }
    }
    if total <= max_width {
        return text.to_string();
    }
    if max_width <= 1 {
        return "\u{2026}".to_string();
    }
    let mut out = String::new();
    let mut used = 1; // leave space for trailing ellipsis
    for ch in text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > max_width {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.push('\u{2026}');
    out
}

/// Strip styling from a line and return its plain-text contents. Test helper.
#[cfg(test)]
pub(crate) fn line_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_to_strings(lines: &[Line<'_>]) -> Vec<String> {
        lines.iter().map(line_text).collect()
    }

    #[test]
    fn edit_diff_renders_header_plus_old_and_new() {
        let old = "alpha\nbeta\ngamma\n";
        let new = "alpha\nBETA\ngamma\n";
        let lines = render_edit_diff("src/lib.rs", old, new, 60, Color::Reset);
        let rendered = lines_to_strings(&lines);
        assert!(rendered[0].contains("Modify src/lib.rs"), "{:?}", rendered);
        assert!(
            rendered.iter().any(|l| l.contains("- beta")),
            "{:?}",
            rendered
        );
        assert!(
            rendered.iter().any(|l| l.contains("+ BETA")),
            "{:?}",
            rendered
        );
    }

    #[test]
    fn edit_diff_truncates_long_diffs() {
        let mut old = String::new();
        let mut new = String::new();
        for i in 0..(MAX_DIFF_LINES + 5) {
            old.push_str(&format!("old{}\n", i));
            new.push_str(&format!("new{}\n", i));
        }
        let lines = render_edit_diff("big.txt", &old, &new, 60, Color::Reset);
        let rendered = lines_to_strings(&lines);
        assert!(
            rendered
                .iter()
                .any(|l| l.contains("\u{2026}") && l.contains("more lines")),
            "expected ellipsis line, got {:?}",
            rendered
        );
    }

    #[test]
    fn write_diff_create_uses_plus_prefix_only() {
        let lines = render_write_diff("new.rs", "fn main() {}\n", "", false, 60, Color::Reset);
        let rendered = lines_to_strings(&lines);
        assert!(rendered[0].contains("Create new.rs"), "{:?}", rendered);
        assert!(
            rendered.iter().any(|l| l.contains("+ fn main()")),
            "{:?}",
            rendered
        );
        // No deletion lines for a file creation
        assert!(rendered.iter().all(|l| !l.starts_with("  - ")));
    }

    #[test]
    fn write_diff_overwrite_shows_diff() {
        let lines = render_write_diff("x.rs", "fn b() {}\n", "fn a() {}\n", true, 60, Color::Reset);
        let rendered = lines_to_strings(&lines);
        assert!(rendered[0].contains("Overwrite x.rs"), "{:?}", rendered);
        assert!(
            rendered.iter().any(|l| l.contains("- fn a()")),
            "{:?}",
            rendered
        );
        assert!(
            rendered.iter().any(|l| l.contains("+ fn b()")),
            "{:?}",
            rendered
        );
    }

    #[test]
    fn fit_to_width_handles_double_width() {
        let s = "한글 테스트 내용";
        let fitted = fit_to_width(s, 6);
        // Display width of fitted output must be <= 6
        let width: usize = fitted
            .chars()
            .map(|c| UnicodeWidthChar::width(c).unwrap_or(0))
            .sum();
        assert!(width <= 6);
    }
}
