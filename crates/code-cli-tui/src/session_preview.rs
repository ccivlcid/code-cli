//! Session preview rows for the `/resume` picker.

use crate::PickerItem;
use code_cli_core::{Session, SessionSummary};
use code_cli_provider::{ContentBlock, Role};
use std::collections::BTreeSet;

pub(crate) fn session_picker_item(summary: &SessionSummary) -> PickerItem {
    let preview = Session::load(&summary.id)
        .ok()
        .map(|session| session_preview(&session))
        .unwrap_or_default();

    PickerItem {
        label: format!(
            "{}  {} msgs  {}",
            summary.updated_at.format("%Y-%m-%d %H:%M"),
            summary.message_count,
            truncate_chars(&preview.last_user, 72)
        ),
        value: summary.id.clone(),
        hint: format!(
            "{} / {} / {} / {}",
            summary.provider,
            if summary.model.is_empty() {
                "default"
            } else {
                summary.model.as_str()
            },
            truncate_left_path(&summary.cwd, 42),
            preview.changed_summary
        ),
        is_separator: false,
    }
}

#[derive(Default)]
struct SessionPreview {
    last_user: String,
    changed_summary: String,
}

fn session_preview(session: &Session) -> SessionPreview {
    let last_user = last_user_prompt(session).unwrap_or_else(|| "no user prompt".to_string());
    let changed_summary = changed_files_summary(session);
    SessionPreview {
        last_user,
        changed_summary,
    }
}

fn last_user_prompt(session: &Session) -> Option<String> {
    session
        .messages
        .iter()
        .rev()
        .find(|message| {
            message.role == Role::User
                && message
                    .content
                    .iter()
                    .all(|block| matches!(block, ContentBlock::Text { .. }))
        })
        .and_then(|message| {
            message.content.iter().find_map(|block| match block {
                ContentBlock::Text { text } => {
                    let compact = compact_preview_text(text);
                    (!compact.is_empty()).then_some(compact)
                }
                _ => None,
            })
        })
}

fn changed_files_summary(session: &Session) -> String {
    let mut files = BTreeSet::new();
    for message in &session.messages {
        for block in &message.content {
            if let ContentBlock::ToolUse { name, input, .. } = block
                && matches!(name.as_str(), "Edit" | "Write" | "MultiEdit")
                && let Some(path) = tool_input_path(input)
            {
                files.insert(path);
            }
        }
    }

    if files.is_empty() {
        return "changed: none".to_string();
    }

    let total = files.len();
    let names = files
        .iter()
        .take(3)
        .map(|path| truncate_left_path(path, 24))
        .collect::<Vec<_>>()
        .join(", ");
    if total > 3 {
        format!("changed: {names} +{}", total - 3)
    } else {
        format!("changed: {names}")
    }
}

fn tool_input_path(input: &serde_json::Value) -> Option<String> {
    ["file_path", "path"]
        .iter()
        .find_map(|key| input.get(key).and_then(|value| value.as_str()))
        .filter(|path| !path.trim().is_empty())
        .map(ToOwned::to_owned)
}

fn compact_preview_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let mut out = text.chars().take(max_chars - 3).collect::<String>();
    out.push_str("...");
    out
}

fn truncate_left_path(path: &str, max_chars: usize) -> String {
    if path.chars().count() <= max_chars {
        return path.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let keep = max_chars - 3;
    let suffix = path
        .chars()
        .rev()
        .take(keep)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>();
    format!("...{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_provider::ApiMessage;

    #[test]
    fn session_preview_uses_last_plain_user_prompt() {
        let mut session = Session::new("test", "openai", "model", "cwd");
        session.messages.push(ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "first request".to_string(),
            }],
        });
        session.messages.push(ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: "tool-1".to_string(),
                content: "ignored tool result".to_string(),
                is_error: false,
            }],
        });
        session.messages.push(ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "latest\n\nrequest".to_string(),
            }],
        });

        let preview = session_preview(&session);

        assert_eq!(preview.last_user, "latest request");
    }

    #[test]
    fn session_preview_summarizes_changed_files() {
        let mut session = Session::new("test", "openai", "model", "cwd");
        session.messages.push(ApiMessage {
            role: Role::Assistant,
            content: vec![
                ContentBlock::ToolUse {
                    id: "tool-1".to_string(),
                    name: "Edit".to_string(),
                    input: serde_json::json!({ "file_path": "src/main.rs" }),
                },
                ContentBlock::ToolUse {
                    id: "tool-2".to_string(),
                    name: "Write".to_string(),
                    input: serde_json::json!({ "file_path": "crates/code-cli-tui/src/lib.rs" }),
                },
            ],
        });

        let preview = session_preview(&session);

        assert!(preview.changed_summary.contains("src/main.rs"));
        assert!(preview.changed_summary.contains("lib.rs"));
    }
}
