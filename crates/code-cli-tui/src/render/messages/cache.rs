//! Per-message rendering cache + per-role line builders.
//!
//! `update_msg_cache` runs once per frame and turns each new `App.messages`
//! entry into a vector of styled `Line`s, plus parallel vectors that map
//! each rendered row back to a tool id (for click targeting) and a file
//! change descriptor (for the change-card hit zones in the gutter).
//!
//! Per-role builders are pure: they push lines into a borrowed `&mut Vec`,
//! so unit tests construct an empty vector and inspect the result without
//! touching `App`.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::render::streaming::assistant_first_line;
use crate::{
    App, MessageChangeTarget, SYM_BULLET, clr, render_assistant_content,
    tools_display::{AssistantBlock, parse_assistant_blocks},
};

use super::heights::rendered_line_height;

/// Pre-render and cache messages to avoid re-rendering markdown+syntect every frame.
/// Also pre-computes per-line wrapped heights at the cached width so
/// `render_messages` does not call `Paragraph::line_count` for every cached
/// line every frame (which is O(N×M) over total lines × messages).
pub(crate) fn update_msg_cache(app: &mut App, messages_area_width: u16) {
    let current_width = messages_area_width;
    if app.render_cache.collapsed != app.tools_collapsed || app.render_cache.width != current_width
    {
        app.render_cache.lines.clear();
        app.render_cache.tool_ids.clear();
        app.render_cache.change_targets.clear();
        app.render_cache.line_heights.clear();
        app.render_cache.collapsed = app.tools_collapsed;
        app.render_cache.width = current_width;
    }
    if app.render_cache.tool_ids.len() != app.render_cache.lines.len()
        || app.render_cache.change_targets.len() != app.render_cache.lines.len()
    {
        app.render_cache.lines.clear();
        app.render_cache.tool_ids.clear();
        app.render_cache.change_targets.clear();
        app.render_cache.line_heights.clear();
    }
    let cached = app.render_cache.lines.len();
    let total = app.messages.len();
    if cached < total {
        let width = current_width.max(40) as usize;
        for i in cached..total {
            let msg = &app.messages[i];
            let mut lines = Vec::new();
            match msg.role.as_str() {
                "user" => cache_user_msg(&msg.content, &mut lines, width),
                "assistant" => {
                    cache_assistant_msg(&msg.content, &mut lines, app.tools_collapsed, width)
                }
                "welcome" => cache_welcome_msg(&msg.content, &mut lines),
                "system" => cache_system_msg(&msg.content, &mut lines),
                _ => {
                    lines.push(Line::from(""));
                    for line in msg.content.lines() {
                        lines.push(Line::from(line.to_string()));
                    }
                }
            }
            let tool_ids = if msg.role == "assistant" {
                assistant_tool_ids_for_rendered_lines(&msg.content, &lines, app.tools_collapsed)
            } else {
                vec![None; lines.len()]
            };
            let change_targets = if msg.role == "assistant" {
                assistant_change_targets_for_rendered_lines(&msg.content, &lines)
            } else {
                vec![None; lines.len()]
            };
            app.render_cache.lines.push(lines);
            app.render_cache.tool_ids.push(tool_ids);
            app.render_cache.change_targets.push(change_targets);
        }
    }
    let heights_cached = app.render_cache.line_heights.len();
    if heights_cached < app.render_cache.lines.len() {
        for i in heights_cached..app.render_cache.lines.len() {
            let heights: Vec<u32> = app.render_cache.lines[i]
                .iter()
                .map(|line| rendered_line_height(line, current_width))
                .collect();
            app.render_cache.line_heights.push(heights);
        }
    }
}

// ── per-role cache builders ───────────────────────────────────

fn cache_user_msg(content: &str, lines: &mut Vec<Line<'static>>, width: usize) {
    lines.push(Line::from(""));
    let style = inverted_user_prompt_style();
    lines.push(Line::from(Span::styled(
        pad_display_width("  You  prompt", width),
        style.add_modifier(Modifier::BOLD),
    )));

    for line in content.lines().chain((content.is_empty()).then_some("")) {
        lines.push(Line::from(Span::styled(
            pad_display_width(format!("  {}", line), width),
            style,
        )));
    }
}

fn inverted_user_prompt_style() -> Style {
    Style::default().fg(clr().text).bg(clr().user_bg)
}

fn pad_display_width(text: impl Into<String>, width: usize) -> String {
    let mut text = text.into();
    let text_width = UnicodeWidthStr::width(text.as_str());
    if text_width < width {
        text.push_str(&" ".repeat(width - text_width));
    }
    text
}

fn cache_assistant_msg(
    content: &str,
    lines: &mut Vec<Line<'static>>,
    collapsed: bool,
    width: usize,
) {
    lines.push(Line::from(""));
    let first_text = content.lines().next().unwrap_or("");
    let trimmed_first = first_text.trim();
    if should_render_assistant_first_line(trimmed_first) {
        lines.push(assistant_first_line(first_text));
        let rest: String = content.lines().skip(1).collect::<Vec<_>>().join("\n");
        if !rest.is_empty() {
            render_assistant_content(&rest, lines, collapsed, width);
        }
    } else {
        render_assistant_content(content, lines, collapsed, width);
    }
}

fn should_render_assistant_first_line(trimmed_first: &str) -> bool {
    if trimmed_first.is_empty()
        || trimmed_first.starts_with(SYM_BULLET)
        || trimmed_first.starts_with("[tool-summary]")
        || trimmed_first.starts_with("[file-change]")
        || trimmed_first.starts_with("[file-preview]")
        || trimmed_first.starts_with('\u{23BF}')
        || trimmed_first.starts_with('\u{2514}')
    {
        return false;
    }
    !is_markdown_block_start(trimmed_first)
}

fn is_markdown_block_start(trimmed: &str) -> bool {
    trimmed.starts_with("```")
        || trimmed.starts_with('#')
        || trimmed.starts_with('>')
        || trimmed.starts_with('|')
        || trimmed.starts_with("---")
        || trimmed.starts_with("***")
        || trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("+ ")
        || starts_with_ordered_list(trimmed)
}

fn starts_with_ordered_list(trimmed: &str) -> bool {
    let Some((number, rest)) = trimmed.split_once('.') else {
        return false;
    };
    !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ')
}

// ── assistant tool-id and change-target back-mapping ─────────

fn assistant_tool_ids_for_rendered_lines(
    content: &str,
    lines: &[Line<'static>],
    collapsed: bool,
) -> Vec<Option<String>> {
    let blocks = parse_assistant_blocks(content);
    let mut ids = if collapsed {
        collapsed_tool_target_ids(&blocks)
    } else {
        expanded_tool_target_ids(&blocks)
    }
    .into_iter();

    lines
        .iter()
        .map(|line| {
            if rendered_line_is_tool_start(line) {
                ids.next()
            } else {
                None
            }
        })
        .collect()
}

fn assistant_change_targets_for_rendered_lines(
    content: &str,
    lines: &[Line<'static>],
) -> Vec<Option<MessageChangeTarget>> {
    let mut targets = expanded_change_targets(content).into_iter();
    lines
        .iter()
        .map(|line| {
            if rendered_line_is_file_change(line) {
                targets.next()
            } else {
                None
            }
        })
        .collect()
}

fn expanded_change_targets(content: &str) -> Vec<MessageChangeTarget> {
    parse_assistant_blocks(content)
        .into_iter()
        .filter_map(|block| match block {
            AssistantBlock::FileChange { op, path, .. } => Some(MessageChangeTarget {
                row_start: 0,
                row_end: 0,
                path: path?,
                op: op?,
            }),
            _ => None,
        })
        .collect()
}

fn expanded_tool_target_ids(blocks: &[AssistantBlock]) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|block| match block {
            AssistantBlock::ToolStart { tool_use_id, .. } => tool_use_id.clone(),
            _ => None,
        })
        .collect()
}

fn collapsed_tool_target_ids(blocks: &[AssistantBlock]) -> Vec<String> {
    let mut ids = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let AssistantBlock::ToolStart { tool_use_id, .. } = &blocks[i] else {
            i += 1;
            continue;
        };
        let mut latest = tool_use_id.clone();
        i += 1;
        while i < blocks.len() {
            match &blocks[i] {
                AssistantBlock::ToolResult(_) | AssistantBlock::Done | AssistantBlock::Error => {
                    i += 1;
                    continue;
                }
                AssistantBlock::Text(text) if text.trim().is_empty() => {
                    i += 1;
                    continue;
                }
                AssistantBlock::ToolStart { tool_use_id, .. } => {
                    latest = tool_use_id.clone().or(latest);
                    i += 1;
                }
                _ => break,
            }
        }
        if let Some(tool_use_id) = latest {
            ids.push(tool_use_id);
        }
    }
    ids
}

fn rendered_line_is_tool_start(line: &Line<'_>) -> bool {
    let text = line_plain_text(line);
    text.trim_start().starts_with(SYM_BULLET)
}

fn rendered_line_is_file_change(line: &Line<'_>) -> bool {
    let text = line_plain_text(line);
    matches!(text.split_whitespace().next(), Some("CREATE" | "MODIFY"))
}

fn line_plain_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect::<Vec<_>>()
        .join("")
}

// ── welcome + system ─────────────────────────────────────────

fn cache_welcome_msg(content: &str, lines: &mut Vec<Line<'static>>) {
    lines.push(Line::from(""));
    let mut in_logo_block = true;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(":: Copyright") {
            in_logo_block = false;
            lines.push(Line::from(""));
            lines.push(render_welcome_copyright_bar());
        } else if in_logo_block && !trimmed.is_empty() {
            lines.push(render_welcome_logo_line(line));
        } else if trimmed.contains('\u{2502}') {
            lines.push(render_welcome_info_line(line));
        } else if trimmed.starts_with("v") && trimmed.len() < 12 {
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default().fg(clr().dim),
            )));
        } else if trimmed.is_empty() {
            lines.push(Line::from(""));
        } else {
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default()
                    .fg(clr().dim)
                    .add_modifier(Modifier::ITALIC),
            )));
        }
    }
    lines.push(Line::from(""));
}

fn render_welcome_logo_line(line: &str) -> Line<'static> {
    Line::from(Span::styled(
        format!("  {}", line),
        Style::default()
            .fg(Color::Rgb(215, 119, 87))
            .add_modifier(Modifier::BOLD),
    ))
}

fn render_welcome_copyright_bar() -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(
            ":: code-cli — open-source Rust coding agent (MIT License) ::",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Rgb(128, 128, 128)),
        ),
    ])
}

/// Render a welcome info line with separators and Label: Value styling.
fn render_welcome_info_line(line: &str) -> Line<'static> {
    let parts: Vec<&str> = line.split('\u{2502}').collect();
    let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(
                " \u{2502} ",
                Style::default().fg(clr().border),
            ));
        }
        if let Some(colon_pos) = part.find(':') {
            let (label, value) = part.split_at(colon_pos + 1);
            spans.push(Span::styled(
                label.to_string(),
                Style::default().fg(clr().dim),
            ));
            spans.push(Span::styled(
                value.to_string(),
                Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                part.to_string(),
                Style::default().fg(clr().text),
            ));
        }
    }
    Line::from(spans)
}

fn cache_system_msg(content: &str, lines: &mut Vec<Line<'static>>) {
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("  \u{25CB} ", Style::default().fg(clr().system)),
        Span::styled(
            content.lines().next().unwrap_or("").to_string(),
            Style::default().fg(clr().system),
        ),
    ]));
    for line in content.lines().skip(1) {
        lines.push(Line::from(Span::styled(
            format!("    {}", line),
            Style::default().fg(clr().dim),
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered_text(lines: &[Line<'static>]) -> String {
        lines
            .iter()
            .flat_map(|line| line.spans.iter().map(|span| span.content.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn assistant_cache_keeps_leading_code_fence_intact() {
        let mut lines = Vec::new();
        cache_assistant_msg("```rust\nlet x = 1;\n```", &mut lines, true, 100);
        let text = rendered_text(&lines);
        assert!(text.contains("\u{250C}\u{2500} rust \u{2500}"));
        assert!(!text.contains("code-cli  ```rust"));
    }

    #[test]
    fn assistant_cache_uses_header_for_plain_first_line() {
        let mut lines = Vec::new();
        cache_assistant_msg("hello\nworld", &mut lines, true, 100);
        let text = rendered_text(&lines);
        assert!(text.contains("code-cli"));
        assert!(text.contains("hello"));
    }

    #[test]
    fn welcome_logo_block_renders_orange_until_copyright_bar() {
        let mut lines = Vec::new();
        cache_welcome_msg("CODE_CLI\n:: Copyright example\nProvider: test", &mut lines);
        let logo_span = &lines[1].spans[0];
        assert_eq!(logo_span.style.fg, Some(Color::Rgb(215, 119, 87)));
        let copyright_line = &lines[3];
        let copyright_span = &copyright_line.spans[1];
        assert_eq!(
            copyright_span.content.as_ref(),
            ":: code-cli — open-source Rust coding agent (MIT License) ::"
        );
        assert_eq!(copyright_span.style.fg, Some(Color::Black));
        assert_eq!(copyright_span.style.bg, Some(Color::Rgb(128, 128, 128)));
        assert_eq!(copyright_line.spans[0].style.bg, None);
    }

    #[test]
    fn user_prompt_cache_renders_inverted_full_width_block() {
        let mut lines = Vec::new();
        cache_user_msg("전체 pull 받아 빌드 해", &mut lines, 40);
        assert_eq!(lines.len(), 3);
        let header = &lines[1].spans[0];
        let prompt = &lines[2].spans[0];
        assert_eq!(header.style.bg, Some(clr().user_bg));
        assert_eq!(header.style.fg, Some(clr().text));
        assert_eq!(prompt.style.bg, Some(clr().user_bg));
        assert!(UnicodeWidthStr::width(header.content.as_ref()) >= 40);
        assert!(UnicodeWidthStr::width(prompt.content.as_ref()) >= 40);
    }

    #[test]
    fn assistant_tool_ids_map_expanded_tool_lines() {
        let content = format!(
            "{} [tool-id:tool-1] Read(src/main.rs)\n   \u{23BF} read src/main.rs\n{} [tool-id:tool-2] Bash($ cargo check)\n",
            SYM_BULLET, SYM_BULLET
        );
        let mut lines = Vec::new();
        cache_assistant_msg(&content, &mut lines, false, 100);
        let ids = assistant_tool_ids_for_rendered_lines(&content, &lines, false);
        assert_eq!(
            ids.into_iter().flatten().collect::<Vec<_>>(),
            vec!["tool-1".to_string(), "tool-2".to_string()]
        );
        let rendered = rendered_text(&lines);
        assert!(!rendered.contains("[tool-id:"));
    }

    #[test]
    fn assistant_tool_ids_map_collapsed_group_to_latest_tool() {
        let content = format!(
            "{} [tool-id:tool-1] Read(src/main.rs)\n   \u{23BF} read src/main.rs\n\n{} [tool-id:tool-2] Bash($ cargo check)\n   \u{23BF} ok\n",
            SYM_BULLET, SYM_BULLET
        );
        let mut lines = Vec::new();
        cache_assistant_msg(&content, &mut lines, true, 100);
        let ids = assistant_tool_ids_for_rendered_lines(&content, &lines, true);
        assert_eq!(
            ids.into_iter().flatten().collect::<Vec<_>>(),
            vec!["tool-2".to_string()]
        );
    }

    #[test]
    fn assistant_change_targets_map_file_change_cards() {
        let content = "[file-change][change:edit|src/main.rs]MODIFY src/main.rs +1 -1\n[file-preview]+ fn main() {}\n";
        let mut lines = Vec::new();
        cache_assistant_msg(content, &mut lines, false, 100);
        let targets = assistant_change_targets_for_rendered_lines(content, &lines);
        let visible_targets = targets.into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(visible_targets.len(), 1);
        assert_eq!(visible_targets[0].path, "src/main.rs");
        assert_eq!(visible_targets[0].op, "edit");
        let rendered = rendered_text(&lines);
        assert!(rendered.contains("MODIFY src/main.rs"));
        assert!(!rendered.contains("[change:"));
    }
}
