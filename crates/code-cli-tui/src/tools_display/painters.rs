//! Low-level paint primitives shared by expanded and collapsed renderers.
//!
//! `render_common_block` is the dispatcher both modes use to paint blocks
//! that look identical in either layout (file changes, previews,
//! summaries, hunk headers, warnings, free-form text). Tool-related blocks
//! are mode-specific and live in `expanded` / `collapsed`.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

use crate::markdown;

use super::blocks::AssistantBlock;

/// Flush accumulated markdown text into indented rendered lines.
pub(super) fn flush_md(md: &mut String, out: &mut Vec<Line<'static>>) {
    if md.is_empty() {
        return;
    }
    for md_line in markdown::render_markdown(md) {
        let mut indented: Vec<Span<'static>> = vec![Span::raw("  ")];
        indented.extend(
            md_line
                .spans
                .into_iter()
                .map(|s| Span::styled(s.content.to_string(), s.style)),
        );
        out.push(Line::from(indented));
    }
    md.clear();
}

/// Render a diff hunk header (@@ line).
pub(super) fn render_hunk_header(line: &str, width: usize) -> Line<'static> {
    let padded = format!("{:<w$}", format!("  {}", line), w = width);
    Line::from(Span::styled(
        padded,
        Style::default()
            .fg(Color::Rgb(130, 170, 220))
            .bg(Color::Rgb(30, 40, 55)),
    ))
}

/// Render a diff +/- line with colored background.
pub(super) fn render_diff_line(line: &str, width: usize, is_add: bool) -> Line<'static> {
    let padded = format!("{:<w$}", format!("  {}", line), w = width);
    let style = if is_add {
        Style::default()
            .fg(Color::Rgb(56, 166, 96))
            .bg(Color::Rgb(34, 92, 43))
    } else {
        Style::default()
            .fg(Color::Rgb(179, 89, 107))
            .bg(Color::Rgb(122, 41, 54))
    };
    Line::from(Span::styled(padded, style))
}

/// Render a warning line (⚠).
pub(super) fn render_warning_line(line: &str) -> Line<'static> {
    Line::from(Span::styled(
        format!("  {}", line),
        Style::default().fg(Color::Rgb(150, 108, 30)),
    ))
}

pub(super) fn render_file_change_text(text: &str, width: usize) -> Line<'static> {
    let padded = format!("  {:<w$}", text, w = width.saturating_sub(2));
    Line::from(Span::styled(
        padded,
        Style::default()
            .fg(Color::Rgb(210, 230, 210))
            .bg(Color::Rgb(28, 58, 42))
            .add_modifier(Modifier::BOLD),
    ))
}

pub(super) fn render_file_preview_text(text: &str, width: usize) -> Line<'static> {
    let is_add = text.trim_start().starts_with('+');
    let bg = if is_add {
        Color::Rgb(24, 55, 34)
    } else {
        Color::Rgb(72, 36, 42)
    };
    let fg = if is_add {
        Color::Rgb(94, 190, 118)
    } else {
        Color::Rgb(220, 112, 130)
    };
    let padded = format!("  {:<w$}", text, w = width.saturating_sub(2));
    Line::from(Span::styled(padded, Style::default().fg(fg).bg(bg)))
}

pub(super) fn render_tool_summary_text(text: &str, width: usize) -> Line<'static> {
    let padded = format!("  {:<w$}", text, w = width.saturating_sub(2));
    Line::from(Span::styled(
        padded,
        Style::default().fg(Color::White).bg(Color::Rgb(44, 50, 62)),
    ))
}

/// Paint blocks whose appearance does not depend on whether tools are
/// expanded or collapsed. Returns `true` when the block was handled and
/// `false` when the caller should fall through to mode-specific logic.
pub(super) fn render_common_block(
    block: &AssistantBlock,
    in_diff_block: &mut bool,
    md_text: &mut String,
    lines: &mut Vec<Line<'static>>,
    width: usize,
    allow_text: bool,
) -> bool {
    match block {
        AssistantBlock::Text(text) if allow_text => {
            render_text_block(text, in_diff_block, md_text, lines, width);
            true
        }
        AssistantBlock::ToolSummary(text) => {
            flush_md(md_text, lines);
            lines.push(render_tool_summary_text(text, width));
            true
        }
        AssistantBlock::FileChange { text, .. } => {
            flush_md(md_text, lines);
            lines.push(render_file_change_text(text, width));
            true
        }
        AssistantBlock::FilePreview(text) => {
            flush_md(md_text, lines);
            lines.push(render_file_preview_text(text, width));
            true
        }
        AssistantBlock::Warning(line) => {
            flush_md(md_text, lines);
            lines.push(render_warning_line(line));
            true
        }
        AssistantBlock::HunkHeader(line) => {
            *in_diff_block = true;
            flush_md(md_text, lines);
            lines.push(render_hunk_header(line, width));
            true
        }
        _ => false,
    }
}

fn render_text_block(
    text: &str,
    in_diff_block: &mut bool,
    md_text: &mut String,
    lines: &mut Vec<Line<'static>>,
    width: usize,
) {
    for line in text.lines() {
        let trimmed = line.trim();
        if *in_diff_block && trimmed.is_empty() {
            *in_diff_block = false;
        }
        if *in_diff_block && trimmed.starts_with("- ") {
            flush_md(md_text, lines);
            lines.push(render_diff_line(line, width, false));
        } else if *in_diff_block && trimmed.starts_with("+ ") {
            flush_md(md_text, lines);
            lines.push(render_diff_line(line, width, true));
        } else {
            md_text.push_str(line);
            md_text.push('\n');
        }
    }
}
