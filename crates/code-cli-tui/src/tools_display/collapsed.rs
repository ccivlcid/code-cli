//! Collapsed mode renderer.
//!
//! Consecutive tool calls are folded into a single header line plus a
//! per-phase breakdown (`Reading code`, `Searching code`, `Editing files`,
//! `Verifying`, ...). A solo tool call stays inline with a `done` /
//! `running` / `failed` chip and its result text. Used as the default view
//! so long tool sequences don't drown the conversation.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::{SYM_BULLET, clr};

use super::blocks::{AssistantBlock, ToolRunStatus, result_text_is_error};
use super::painters::{flush_md, render_common_block};

pub(super) fn render_assistant_blocks_collapsed(
    blocks: &[AssistantBlock],
    lines: &mut Vec<Line<'static>>,
    width: usize,
) {
    let mut md_text = String::new();
    let mut i = 0;
    let mut in_diff_block = false;

    while i < blocks.len() {
        match &blocks[i] {
            AssistantBlock::ToolStart { .. } => {
                flush_md(&mut md_text, lines);
                let (tool_lines, end) = collect_and_render_tool_group_blocks(blocks, i);
                lines.extend(tool_lines);
                i = end;
            }
            AssistantBlock::ToolResult(_) | AssistantBlock::Done | AssistantBlock::Error => {
                i += 1;
            }
            block => {
                render_common_block(block, &mut in_diff_block, &mut md_text, lines, width, true);
                i += 1;
            }
        }
    }
    flush_md(&mut md_text, lines);
}

fn collect_and_render_tool_group_blocks(
    blocks: &[AssistantBlock],
    start: usize,
) -> (Vec<Line<'static>>, usize) {
    let mut items = Vec::new();
    let mut group_status = ToolRunStatus::Done;
    let mut j = start;
    while j < blocks.len() {
        let AssistantBlock::ToolStart { text, .. } = &blocks[j] else {
            break;
        };
        let mut item = ToolRenderItem::from_start_text(text);
        j += 1;
        if let Some(AssistantBlock::ToolResult(result)) = blocks.get(j) {
            item.result = truncate_result_text(result);
            item.status = if result_text_is_error(result) {
                ToolRunStatus::Failed
            } else {
                ToolRunStatus::Done
            };
            j += 1;
        }
        while matches!(
            blocks.get(j),
            Some(AssistantBlock::Done | AssistantBlock::Error)
        ) {
            if matches!(blocks.get(j), Some(AssistantBlock::Error)) {
                item.status = ToolRunStatus::Failed;
            }
            j += 1;
        }
        group_status = group_status.combine(item.status);
        items.push(item);
        while matches!(blocks.get(j), Some(AssistantBlock::Text(text)) if text.trim().is_empty()) {
            j += 1;
        }
    }

    let mut result = Vec::new();
    if items.len() == 1 {
        render_single_tool_collapsed_block(blocks, start, &mut result);
    } else {
        render_multi_tool_collapsed(&items, group_status, &mut result);
    }
    (result, j)
}

fn tool_name_from_start_text(text: &str) -> String {
    if let Some(paren) = text.find('(') {
        text[..paren].to_string()
    } else {
        text.split_whitespace().next().unwrap_or("Tool").to_string()
    }
}

fn tool_param_from_start_text(text: &str) -> String {
    if let Some(start) = text.find('(') {
        return text
            .rfind(')')
            .map(|end| text[start + 1..end].to_string())
            .unwrap_or_default();
    }
    let Some(name) = text.split_whitespace().next() else {
        return String::new();
    };
    text.get(name.len()..)
        .unwrap_or_default()
        .trim()
        .trim_start_matches('$')
        .trim()
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolPhase {
    Reading,
    Searching,
    Editing,
    Writing,
    Verifying,
    Running,
    Other,
}

impl ToolPhase {
    const ORDER: [Self; 7] = [
        Self::Reading,
        Self::Searching,
        Self::Editing,
        Self::Writing,
        Self::Verifying,
        Self::Running,
        Self::Other,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Reading => "Reading code",
            Self::Searching => "Searching code",
            Self::Editing => "Editing files",
            Self::Writing => "Writing files",
            Self::Verifying => "Verifying",
            Self::Running => "Running commands",
            Self::Other => "Using tools",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ToolRenderItem {
    text: String,
    phase: ToolPhase,
    status: ToolRunStatus,
    result: String,
}

impl ToolRenderItem {
    fn from_start_text(text: &str) -> Self {
        let name = tool_name_from_start_text(text);
        let param = tool_param_from_start_text(text);
        Self {
            text: text.to_string(),
            phase: tool_phase(&name, &param),
            status: ToolRunStatus::Running,
            result: String::new(),
        }
    }
}

fn tool_phase(name: &str, param: &str) -> ToolPhase {
    match name {
        "Read" => ToolPhase::Reading,
        "Grep" | "Glob" | "GraphQuery" => ToolPhase::Searching,
        "Edit" | "Update" | "Create" => ToolPhase::Editing,
        "Write" => ToolPhase::Writing,
        "Bash" if is_verify_command(param) => ToolPhase::Verifying,
        "Bash" => ToolPhase::Running,
        _ => ToolPhase::Other,
    }
}

fn is_verify_command(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    [
        "cargo check",
        "cargo test",
        "cargo clippy",
        "cargo fmt",
        "test",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn render_single_tool_collapsed_block(
    blocks: &[AssistantBlock],
    i: usize,
    lines: &mut Vec<Line<'static>>,
) {
    let tool_text = match &blocks[i] {
        AssistantBlock::ToolStart { text, .. } => text.as_str(),
        _ => "Tool",
    };
    let result_text = match blocks.get(i + 1) {
        Some(AssistantBlock::ToolResult(result)) => truncate_result_text(result),
        _ => String::new(),
    };
    let status = tool_status_at(blocks, i);
    render_single_tool_collapsed_line(tool_text, &result_text, status, lines);
}

fn truncate_result_text(text: &str) -> String {
    let short: String = text.chars().take(50).collect();
    if short.len() < text.len() {
        format!("{}...", short)
    } else {
        short
    }
}

fn tool_status_at(blocks: &[AssistantBlock], i: usize) -> ToolRunStatus {
    let mut status = ToolRunStatus::Running;
    if let Some(AssistantBlock::ToolResult(result)) = blocks.get(i + 1) {
        status = if result_text_is_error(result) {
            ToolRunStatus::Failed
        } else {
            ToolRunStatus::Done
        };
    }
    if matches!(blocks.get(i + 1), Some(AssistantBlock::Error))
        || matches!(blocks.get(i + 2), Some(AssistantBlock::Error))
    {
        status = ToolRunStatus::Failed;
    }
    status
}

fn render_single_tool_collapsed_line(
    tool_text: &str,
    result_text: &str,
    status: ToolRunStatus,
    lines: &mut Vec<Line<'static>>,
) {
    let status_style = tool_status_style(status);
    let name = tool_name_from_start_text(tool_text);
    let param = tool_param_from_start_text(tool_text);
    let phase = tool_phase(&name, &param);
    let mut spans = vec![
        Span::styled(
            format!("  {} ", SYM_BULLET),
            Style::default().fg(clr().tool),
        ),
        Span::styled(
            format!(" {} ", phase.title()),
            Style::default().fg(clr().tool).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {} ", status.label()), status_style),
        Span::styled(tool_text.to_string(), Style::default().fg(clr().text)),
    ];
    if !result_text.is_empty() {
        spans.push(Span::styled(format!(" - {}", result_text), status_style));
        spans.push(Span::styled(
            "  Ctrl+T output",
            Style::default().fg(clr().dim),
        ));
    }
    lines.push(Line::from(spans));
}

fn tool_status_style(status: ToolRunStatus) -> Style {
    let color = match status {
        ToolRunStatus::Done => clr().success,
        ToolRunStatus::Failed => clr().error,
        ToolRunStatus::Running => clr().dim,
    };
    Style::default().fg(color)
}

fn render_multi_tool_collapsed(
    items: &[ToolRenderItem],
    status: ToolRunStatus,
    lines: &mut Vec<Line<'static>>,
) {
    lines.push(Line::from(vec![
        Span::styled(
            format!("  {} ", SYM_BULLET),
            Style::default().fg(clr().tool),
        ),
        Span::styled(
            " Tool work ".to_string(),
            Style::default().fg(clr().tool).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {} ", status.label()), tool_status_style(status)),
        Span::styled(
            format!(" {} calls", items.len()),
            Style::default().fg(clr().dim),
        ),
        Span::styled("  Ctrl+O expand", Style::default().fg(clr().dim)),
    ]));
    for phase in ToolPhase::ORDER {
        render_tool_phase_group(phase, items, lines);
    }
}

fn render_tool_phase_group(
    phase: ToolPhase,
    items: &[ToolRenderItem],
    lines: &mut Vec<Line<'static>>,
) {
    let phase_items: Vec<&ToolRenderItem> =
        items.iter().filter(|item| item.phase == phase).collect();
    if phase_items.is_empty() {
        return;
    }
    lines.push(render_tool_phase_header(phase, phase_items.len()));
    for item in phase_items.into_iter().take(4) {
        lines.push(render_tool_item_line(item));
    }
}

fn render_tool_phase_header(phase: ToolPhase, count: usize) -> Line<'static> {
    Line::from(vec![
        Span::styled("    ".to_string(), Style::default()),
        Span::styled(
            format!("{} ", phase.title()),
            Style::default().fg(clr().tool).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("{} call(s)", count), Style::default().fg(clr().dim)),
    ])
}

fn render_tool_item_line(item: &ToolRenderItem) -> Line<'static> {
    let detail = if item.result.is_empty() {
        item.text.clone()
    } else {
        format!("{} - {}", item.text, item.result)
    };
    Line::from(vec![
        Span::styled("      ".to_string(), Style::default()),
        Span::styled(
            format!("{:<7}", item.status.label()),
            tool_status_style(item.status).add_modifier(Modifier::BOLD),
        ),
        Span::styled(detail, Style::default().fg(clr().text)),
    ])
}
