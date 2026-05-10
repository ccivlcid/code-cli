//! Assistant-message block model.
//!
//! `AssistantBlock` is the structured form of a message after parsing —
//! every renderer, click-target builder, and test inspects this enum
//! instead of re-running line-prefix string matches. `parse_assistant_blocks`
//! is the single entry that turns a flat assistant-message string into the
//! ordered block sequence.

use super::format::{ChangeLine, ToolStartLine, parse_file_change_line, parse_tool_start_line};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TranscriptLine<'a> {
    ToolStart(ToolStartLine<'a>),
    ToolResult(&'a str),
    ToolSummary,
    FileChange(ChangeLine<'a>),
    FilePreview,
    Done,
    Error,
    HunkHeader,
    Warning,
    Other,
}

impl<'a> TranscriptLine<'a> {
    pub(super) fn parse(trimmed: &'a str) -> Self {
        if let Some(start) = parse_tool_start_line(trimmed) {
            return Self::ToolStart(start);
        }
        if let Some(text) = trimmed
            .strip_prefix('\u{23BF}')
            .or_else(|| trimmed.strip_prefix('\u{2514}'))
        {
            return Self::ToolResult(text.trim());
        }
        if trimmed == "[done]" {
            return Self::Done;
        }
        if trimmed == "[error]" {
            return Self::Error;
        }
        if trimmed.starts_with("[tool-summary]") {
            return Self::ToolSummary;
        }
        if let Some(change) = parse_file_change_line(trimmed) {
            return Self::FileChange(change);
        }
        if trimmed.starts_with("[file-preview]") {
            return Self::FilePreview;
        }
        if trimmed.starts_with("@@ ") {
            return Self::HunkHeader;
        }
        if trimmed.starts_with('\u{26A0}') {
            return Self::Warning;
        }
        Self::Other
    }
}

pub(super) fn result_text_is_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("error") || lower.contains("failed") || text.contains('\u{2717}')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ToolRunStatus {
    Done,
    Failed,
    Running,
}

impl ToolRunStatus {
    pub(super) fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Failed, _) | (_, Self::Failed) => Self::Failed,
            (Self::Running, _) | (_, Self::Running) => Self::Running,
            (Self::Done, Self::Done) => Self::Done,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Running => "running",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AssistantBlock {
    Text(String),
    ToolStart {
        text: String,
        tool_use_id: Option<String>,
    },
    ToolResult(String),
    ToolSummary(String),
    FileChange {
        text: String,
        op: Option<String>,
        path: Option<String>,
    },
    FilePreview(String),
    Done,
    Error,
    HunkHeader(String),
    Warning(String),
}

pub(crate) fn parse_assistant_blocks(content: &str) -> Vec<AssistantBlock> {
    let mut blocks = Vec::new();
    let mut text = String::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let block = match TranscriptLine::parse(trimmed) {
            TranscriptLine::ToolStart(start) => Some(AssistantBlock::ToolStart {
                text: start.text.to_string(),
                tool_use_id: start.tool_use_id.map(ToString::to_string),
            }),
            TranscriptLine::ToolResult(result) => {
                Some(AssistantBlock::ToolResult(result.to_string()))
            }
            TranscriptLine::ToolSummary => Some(AssistantBlock::ToolSummary(
                trimmed
                    .strip_prefix("[tool-summary]")
                    .unwrap_or(trimmed)
                    .to_string(),
            )),
            TranscriptLine::FileChange(change) => Some(AssistantBlock::FileChange {
                text: change.text.to_string(),
                op: change.op.map(ToString::to_string),
                path: change.path.map(ToString::to_string),
            }),
            TranscriptLine::FilePreview => Some(AssistantBlock::FilePreview(
                trimmed
                    .strip_prefix("[file-preview]")
                    .unwrap_or(trimmed)
                    .to_string(),
            )),
            TranscriptLine::Done => Some(AssistantBlock::Done),
            TranscriptLine::Error => Some(AssistantBlock::Error),
            TranscriptLine::HunkHeader => Some(AssistantBlock::HunkHeader(line.to_string())),
            TranscriptLine::Warning => Some(AssistantBlock::Warning(line.to_string())),
            TranscriptLine::Other => None,
        };
        if let Some(block) = block {
            push_text_block(&mut blocks, &mut text);
            blocks.push(block);
        } else {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
    }
    push_text_block(&mut blocks, &mut text);
    blocks
}

fn push_text_block(blocks: &mut Vec<AssistantBlock>, text: &mut String) {
    if text.is_empty() {
        return;
    }
    blocks.push(AssistantBlock::Text(std::mem::take(text)));
}
