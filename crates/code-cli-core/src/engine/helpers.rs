//! Free-function helpers used by [`super::Engine`].

use std::collections::BTreeSet;

use code_cli_provider::{ApiMessage, ContentBlock, Role};

/// Concatenate the text from any `ContentBlock::Text` entries in `content`.
/// Used by `submit_with_content` to derive a string for keyword and skill
/// matching when the user message also contains non-text blocks (images).
pub(super) fn join_text_blocks(content: &[ContentBlock]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for block in content {
        if let ContentBlock::Text { text } = block {
            parts.push(text.as_str());
        }
    }
    parts.join("\n")
}

pub(super) fn remove_cancelled_user_only_turn(messages: &mut Vec<ApiMessage>, base_len: usize) {
    if messages.len() == base_len + 1
        && messages
            .last()
            .is_some_and(|message| message.role == Role::User)
    {
        messages.truncate(base_len);
    }
}

pub(super) fn append_mention_context(prompt: &mut String, user_input: &str, cwd: &std::path::Path) {
    if let Some(section) = crate::mentions::format_mention_context(user_input, cwd) {
        prompt.push_str(&section);
    }
}

pub(super) fn active_skill_tool_whitelist(
    skills: &[(String, String, Vec<String>)],
) -> Option<Vec<String>> {
    let mut allowed = BTreeSet::new();
    for (_, _, tools) in skills {
        for tool in tools {
            let trimmed = tool.trim();
            if !trimmed.is_empty() {
                allowed.insert(trimmed.to_string());
            }
        }
    }
    if allowed.is_empty() {
        None
    } else {
        Some(allowed.into_iter().collect())
    }
}
