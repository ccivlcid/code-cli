//! Expanded mode renderer.
//!
//! Each tool call gets its own bullet row with a colored marker and the
//! full result line below it. No grouping or summarisation — the renderer
//! walks the block stream, picks bullet color from the immediate next
//! block (`ToolResult` text vs. `Error`), and emits a styled row pair.

use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::{SYM_BULLET, clr};

use super::blocks::{AssistantBlock, result_text_is_error};
use super::painters::{flush_md, render_common_block};

pub(super) fn render_assistant_blocks_expanded(
    blocks: &[AssistantBlock],
    lines: &mut Vec<Line<'static>>,
    width: usize,
) {
    let mut md_text = String::new();
    let mut in_diff_block = false;

    for (idx, block) in blocks.iter().enumerate() {
        match block {
            AssistantBlock::ToolStart { text, .. } => {
                flush_md(&mut md_text, lines);
                let has_result = matches!(blocks.get(idx + 1), Some(AssistantBlock::ToolResult(_)));
                let is_error = blocks.get(idx + 1).is_some_and(|block| match block {
                    AssistantBlock::ToolResult(text) => result_text_is_error(text),
                    AssistantBlock::Error => true,
                    _ => false,
                }) || matches!(blocks.get(idx + 2), Some(AssistantBlock::Error));
                let bullet_color = if is_error {
                    clr().error
                } else if has_result {
                    clr().success
                } else {
                    clr().dim
                };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {} ", SYM_BULLET),
                        Style::default().fg(bullet_color),
                    ),
                    Span::styled(
                        text.to_string(),
                        Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
                    ),
                ]));
            }
            AssistantBlock::ToolResult(result_text) => {
                flush_md(&mut md_text, lines);
                lines.push(Line::from(Span::styled(
                    format!("    \u{23BF}  {}", result_text),
                    Style::default().fg(clr().dim),
                )));
                lines.push(Line::from(""));
            }
            AssistantBlock::Done | AssistantBlock::Error => {}
            block => {
                render_common_block(block, &mut in_diff_block, &mut md_text, lines, width, true);
            }
        }
    }
    flush_md(&mut md_text, lines);
}
