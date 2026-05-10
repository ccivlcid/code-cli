//! Assistant-message rendering pipeline.
//!
//! - [`format`] turns engine tool-call events into the bullet rows that show
//!   up in the message log, and parses them back into structured records.
//! - [`blocks`] is the structured form of a parsed assistant message.
//! - [`painters`] holds the low-level paint primitives shared by both
//!   render modes.
//! - [`expanded`] paints the verbose tool transcript (one bullet per call).
//! - [`collapsed`] paints the grouped summary view used by default.
//!
//! Public surface (kept identical to the pre-split file so `app.rs` and the
//! cache layer don't need to change): `format_tool_start`,
//! `format_tool_start_line`, `parse_tool_start_line`, `parse_file_change_line`,
//! `short_path`, `format_elapsed`, `AssistantBlock`, `parse_assistant_blocks`,
//! `render_assistant_content`, `render_assistant_blocks`.

mod blocks;
mod collapsed;
mod expanded;
mod format;
mod painters;

pub(crate) use blocks::{AssistantBlock, parse_assistant_blocks};
pub(crate) use format::{
    format_elapsed, format_tool_start, format_tool_start_line, parse_file_change_line,
    parse_tool_start_line, short_path,
};

/// Render assistant message content: tool indicator lines get their own
/// colour; everything else is passed through the markdown renderer. When
/// `collapsed` is true, tool result lines (⎿) are folded into the summary
/// view. `width` is used to pad diff lines to full terminal width.
pub(crate) fn render_assistant_content(
    content: &str,
    lines: &mut Vec<ratatui::text::Line<'static>>,
    collapsed: bool,
    width: usize,
) {
    let blocks = parse_assistant_blocks(content);
    render_assistant_blocks(&blocks, lines, collapsed, width);
}

pub(crate) fn render_assistant_blocks(
    blocks: &[AssistantBlock],
    lines: &mut Vec<ratatui::text::Line<'static>>,
    collapsed: bool,
    width: usize,
) {
    if collapsed {
        collapsed::render_assistant_blocks_collapsed(blocks, lines, width);
    } else {
        expanded::render_assistant_blocks_expanded(blocks, lines, width);
    }
}

#[cfg(test)]
mod tests {
    use super::blocks::result_text_is_error;
    use super::*;
    use crate::SYM_BULLET;

    /// Test-only entry that mirrors the prod `render_assistant_content` but
    /// hardcodes `collapsed=true` so the test for the collapsed group view
    /// stays self-contained.
    fn render_assistant_content_collapsed(
        content: &str,
        lines: &mut Vec<ratatui::text::Line<'static>>,
        width: usize,
    ) {
        render_assistant_content(content, lines, true, width);
    }

    #[test]
    fn test_format_tool_start_read() {
        let input = serde_json::json!({"file_path": "/home/user/project/src/main.rs"});
        assert_eq!(
            format_tool_start("Read", &input),
            format!("Read  {}", short_path("/home/user/project/src/main.rs"))
        );
    }

    #[test]
    fn test_format_tool_start_bash() {
        let input = serde_json::json!({"command": "echo hello"});
        assert_eq!(format_tool_start("Bash", &input), "Bash  $ echo hello");
    }

    #[test]
    fn test_format_tool_start_grep() {
        let input = serde_json::json!({"pattern": "fn main"});
        assert_eq!(format_tool_start("Grep", &input), "Grep(\"fn main\")");
    }

    #[test]
    fn test_format_tool_start_glob() {
        let input = serde_json::json!({"pattern": "**/*.rs"});
        assert_eq!(format_tool_start("Glob", &input), "Glob(**/*.rs)");
    }

    #[test]
    fn test_format_tool_start_edit_update() {
        let input = serde_json::json!({"file_path": "/home/user/project/src/main.rs", "old_string": "fn old()", "new_string": "fn new()"});
        assert_eq!(
            format_tool_start("Edit", &input),
            format!("Update  {}", short_path("/home/user/project/src/main.rs"))
        );
    }

    #[test]
    fn test_format_tool_start_edit_create() {
        let input = serde_json::json!({"file_path": "/home/user/project/src/new.rs", "old_string": "", "new_string": "fn new()"});
        assert_eq!(
            format_tool_start("Edit", &input),
            format!("Create  {}", short_path("/home/user/project/src/new.rs"))
        );
    }

    #[test]
    fn test_short_path() {
        assert_eq!(short_path("main.rs"), "main.rs");
        assert_eq!(short_path("src/main.rs"), "src/main.rs");
        assert_eq!(
            short_path("/home/user/project/src/main.rs"),
            "…/src/main.rs"
        );
    }

    #[test]
    fn test_format_elapsed() {
        assert_eq!(
            format_elapsed(std::time::Duration::from_millis(500)),
            "500ms"
        );
        assert_eq!(format_elapsed(std::time::Duration::from_secs(3)), "3.0s");
        assert_eq!(format_elapsed(std::time::Duration::from_secs(90)), "1m30s");
    }

    #[test]
    fn test_parse_assistant_blocks_extracts_typed_tool_and_change_blocks() {
        let content = format!(
            "intro\n{} [tool-id:tool-1] Read(src/main.rs)\n   \u{23BF} read src/main.rs, 10 lines\n[file-change][change:edit|src/main.rs]MODIFY src/main.rs +1 -1\n[file-preview]+ fn main() {{}}\n[tool-summary]read 1 file\n",
            SYM_BULLET
        );

        let blocks = parse_assistant_blocks(&content);

        assert_eq!(
            blocks,
            vec![
                AssistantBlock::Text("intro".to_string()),
                AssistantBlock::ToolStart {
                    text: "Read(src/main.rs)".to_string(),
                    tool_use_id: Some("tool-1".to_string()),
                },
                AssistantBlock::ToolResult("read src/main.rs, 10 lines".to_string()),
                AssistantBlock::FileChange {
                    text: "MODIFY src/main.rs +1 -1".to_string(),
                    op: Some("edit".to_string()),
                    path: Some("src/main.rs".to_string()),
                },
                AssistantBlock::FilePreview("+ fn main() {}".to_string()),
                AssistantBlock::ToolSummary("read 1 file".to_string()),
            ]
        );
    }

    #[test]
    fn test_collapsed_single_tool_shows_details_hint() {
        let mut lines = Vec::new();
        let content = format!(
            "{} Read(src/main.rs)\n   \u{23BF} read src/main.rs, 10 lines\n",
            SYM_BULLET
        );

        render_assistant_content_collapsed(&content, &mut lines, 80);

        let rendered = lines[0]
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("Read(src/main.rs)"));
        assert!(rendered.contains("done"));
        assert!(rendered.contains("Ctrl+T output"));
    }

    #[test]
    fn test_block_renderer_expanded_renders_tool_and_change_blocks() {
        let blocks = vec![
            AssistantBlock::ToolStart {
                text: "Read(src/main.rs)".to_string(),
                tool_use_id: Some("tool-1".to_string()),
            },
            AssistantBlock::ToolResult("read src/main.rs, 10 lines".to_string()),
            AssistantBlock::FileChange {
                text: "MODIFY src/main.rs +1 -1".to_string(),
                op: Some("edit".to_string()),
                path: Some("src/main.rs".to_string()),
            },
            AssistantBlock::FilePreview("+ fn main() {}".to_string()),
        ];
        let mut lines = Vec::new();

        render_assistant_blocks(&blocks, &mut lines, false, 100);

        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("Read(src/main.rs)"));
        assert!(rendered.contains("read src/main.rs, 10 lines"));
        assert!(rendered.contains("MODIFY src/main.rs +1 -1"));
        assert!(rendered.contains("+ fn main() {}"));
        assert!(!rendered.contains("[tool-id:"));
        assert!(!rendered.contains("[change:"));
    }

    #[test]
    fn test_block_renderer_collapsed_groups_tools() {
        let blocks = vec![
            AssistantBlock::ToolStart {
                text: "Read(src/main.rs)".to_string(),
                tool_use_id: Some("tool-1".to_string()),
            },
            AssistantBlock::ToolResult("read src/main.rs, 10 lines".to_string()),
            AssistantBlock::Text(String::new()),
            AssistantBlock::ToolStart {
                text: "Bash($ cargo check)".to_string(),
                tool_use_id: Some("tool-2".to_string()),
            },
            AssistantBlock::ToolResult("ok, no output".to_string()),
        ];
        let mut lines = Vec::new();

        render_assistant_blocks(&blocks, &mut lines, true, 100);

        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("Tool work"));
        assert!(rendered.contains("2 calls"));
        assert!(rendered.contains("Reading code"));
        assert!(rendered.contains("Verifying"));
        assert!(rendered.contains("done"));
        assert!(rendered.contains("Read"));
        assert!(rendered.contains("Bash"));
        assert!(rendered.contains("Ctrl+O expand"));
    }

    #[test]
    fn test_block_renderer_collapsed_surfaces_failed_status() {
        let blocks = vec![
            AssistantBlock::ToolStart {
                text: "Bash($ cargo test)".to_string(),
                tool_use_id: Some("tool-1".to_string()),
            },
            AssistantBlock::ToolResult("command failed: exit 1".to_string()),
            AssistantBlock::Error,
        ];
        let mut lines = Vec::new();

        render_assistant_blocks(&blocks, &mut lines, true, 100);

        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("failed"));
        assert!(rendered.contains("command failed: exit 1"));
    }

    #[test]
    fn test_block_renderer_collapsed_group_prioritizes_failed_status() {
        let blocks = vec![
            AssistantBlock::ToolStart {
                text: "Read(src/main.rs)".to_string(),
                tool_use_id: Some("tool-1".to_string()),
            },
            AssistantBlock::ToolResult("read src/main.rs, 10 lines".to_string()),
            AssistantBlock::ToolStart {
                text: "Bash($ cargo test)".to_string(),
                tool_use_id: Some("tool-2".to_string()),
            },
            AssistantBlock::ToolResult("command failed: exit 1".to_string()),
        ];
        let mut lines = Vec::new();

        render_assistant_blocks(&blocks, &mut lines, true, 100);

        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("Tool work"));
        assert!(rendered.contains("2 calls"));
        assert!(rendered.contains("failed"));
        assert!(rendered.contains("Ctrl+O expand"));
    }

    #[test]
    fn test_block_renderer_collapsed_surfaces_running_status() {
        let blocks = vec![AssistantBlock::ToolStart {
            text: "Read(src/main.rs)".to_string(),
            tool_use_id: Some("tool-1".to_string()),
        }];
        let mut lines = Vec::new();

        render_assistant_blocks(&blocks, &mut lines, true, 100);

        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();
        assert!(rendered.contains("running"));
        assert!(!rendered.contains("Ctrl+T output"));
    }

    #[test]
    fn test_result_error_detection_handles_text_errors() {
        assert!(result_text_is_error("error reading src/main.rs: missing"));
        assert!(result_text_is_error("command failed: exit 1"));
        assert!(!result_text_is_error("read src/main.rs, 10 lines"));
    }
}
