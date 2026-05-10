use anyhow::Result;
use chrono::{DateTime, Utc};
use code_cli_provider::{ApiMessage, ContentBlock};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

const SESSION_TEXT_BLOCK_MAX_BYTES: usize = 256 * 1024;
const SESSION_TOOL_RESULT_MAX_BYTES: usize = 256 * 1024;
const SESSION_IMAGE_INLINE_MAX_BASE64_BYTES: usize = 512 * 1024;
const SESSION_TRIM_HEAD_BYTES: usize = 64 * 1024;
const SESSION_TRIM_TAIL_BYTES: usize = 64 * 1024;

/// Return a session-save copy with oversized payloads reduced for disk storage.
///
/// This intentionally runs only at persistence boundaries. The live engine
/// conversation keeps the original content so the current turn does not lose
/// context just because the session JSON needs to remain loadable.
pub(crate) fn sanitize_messages_for_save(messages: &[ApiMessage]) -> Vec<ApiMessage> {
    messages.iter().map(sanitize_message_for_save).collect()
}

fn sanitize_message_for_save(message: &ApiMessage) -> ApiMessage {
    ApiMessage {
        role: message.role.clone(),
        content: message
            .content
            .iter()
            .map(sanitize_block_for_save)
            .collect(),
    }
}

fn sanitize_block_for_save(block: &ContentBlock) -> ContentBlock {
    match block {
        ContentBlock::Text { text } => ContentBlock::Text {
            text: trim_large_text(text, SESSION_TEXT_BLOCK_MAX_BYTES, "text block"),
        },
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => ContentBlock::ToolResult {
            tool_use_id: tool_use_id.clone(),
            content: trim_large_text(content, SESSION_TOOL_RESULT_MAX_BYTES, "tool result"),
            is_error: *is_error,
        },
        ContentBlock::Image { source } => sanitize_image_block(source),
        ContentBlock::ToolUse { .. } => block.clone(),
    }
}

fn sanitize_image_block(source: &code_cli_provider::ImageSource) -> ContentBlock {
    if source.data.len() <= SESSION_IMAGE_INLINE_MAX_BASE64_BYTES {
        return ContentBlock::Image {
            source: source.clone(),
        };
    }

    let raw_bytes = source.data.len().saturating_mul(3) / 4;
    ContentBlock::Text {
        text: format!(
            "[Image omitted from saved session: media_type={}, base64_bytes={}, approx_raw_bytes={}. Live conversation retained the original image before save.]",
            source.media_type,
            source.data.len(),
            raw_bytes
        ),
    }
}

fn trim_large_text(text: &str, max_bytes: usize, label: &str) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }

    let head = utf8_prefix(text, SESSION_TRIM_HEAD_BYTES);
    let tail = utf8_suffix(text, SESSION_TRIM_TAIL_BYTES);
    let omitted = text
        .len()
        .saturating_sub(head.len())
        .saturating_sub(tail.len());
    format!(
        "{head}\n\n[Session save trimmed {label}; omitted {omitted} bytes from the middle.]\n\n{tail}"
    )
}

fn utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn utf8_suffix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut start = text.len().saturating_sub(max_bytes);
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

/// A saved conversation session.
#[derive(Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub provider: String,
    pub model: String,
    pub cwd: String,
    pub messages: Vec<ApiMessage>,
    /// Cumulative per-tool call counts across all turns of this session.
    /// Powers GraphQuery vs Grep A/B telemetry. `serde(default)` keeps older
    /// session files (which lack this field) loadable as an empty map.
    #[serde(default)]
    pub tool_use_count: HashMap<String, u32>,
    /// Cumulative count of turns where the model called `Grep` before the
    /// first `GraphQuery` in that turn — the anti-pattern the GraphQuery
    /// prompt steering aims to eliminate. Persisted so resumed sessions
    /// keep the running tally instead of resetting to 0 on every reload.
    /// `serde(default)` keeps older session files loadable as 0.
    #[serde(default)]
    pub grep_before_graph_in_turn: u32,
}

/// Lightweight summary shown in `/sessions` listing.
#[derive(Debug, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub updated_at: DateTime<Utc>,
    pub provider: String,
    pub model: String,
    pub cwd: String,
    pub message_count: usize,
}

impl Session {
    /// Return true when a session ID is safe to use as a filename stem.
    pub fn is_valid_id(id: &str) -> bool {
        !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }

    /// Create a new empty session with the given metadata.
    pub fn new(id: &str, provider: &str, model: &str, cwd: &str) -> Self {
        let now = Utc::now();
        Self {
            id: id.to_string(),
            created_at: now,
            updated_at: now,
            provider: provider.to_string(),
            model: model.to_string(),
            cwd: cwd.to_string(),
            messages: Vec::new(),
            tool_use_count: HashMap::new(),
            grep_before_graph_in_turn: 0,
        }
    }

    /// Save session to `~/.code-cli/sessions/{id}.json`.
    pub fn save(&self) -> Result<()> {
        validate_session_id(&self.id)?;
        let dir = sessions_dir();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.json", self.id));
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// Load a session by ID from disk.
    pub fn load(id: &str) -> Result<Self> {
        validate_session_id(id)?;
        let path = sessions_dir().join(format!("{}.json", id));
        let json = std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("Session '{}' not found: {}", id, e))?;
        Ok(serde_json::from_str(&json)?)
    }

    /// List all sessions, sorted by `updated_at` descending.
    pub fn list() -> Result<Vec<SessionSummary>> {
        let dir = sessions_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut summaries: Vec<SessionSummary> = std::fs::read_dir(&dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("json"))
            .filter_map(|entry| {
                let json = std::fs::read_to_string(entry.path()).ok()?;
                let session: Session = serde_json::from_str(&json).ok()?;
                if !Self::is_valid_id(&session.id) {
                    return None;
                }
                Some(SessionSummary {
                    id: session.id,
                    updated_at: session.updated_at,
                    provider: session.provider,
                    model: session.model,
                    cwd: session.cwd,
                    message_count: session.messages.len(),
                })
            })
            .collect();

        summaries.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(summaries)
    }

    /// Alias for `load` — restores a session by ID.
    pub fn resume(id: &str) -> Result<Self> {
        Self::load(id)
    }
}

fn validate_session_id(id: &str) -> Result<()> {
    if Session::is_valid_id(id) {
        Ok(())
    } else {
        anyhow::bail!(
            "Invalid session ID '{}'. Use only ASCII letters, numbers, and '-'.",
            id
        )
    }
}

fn sessions_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".code-cli")
        .join("sessions")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_message_with_block(block: ContentBlock) -> ApiMessage {
        ApiMessage {
            role: code_cli_provider::Role::User,
            content: vec![block],
        }
    }

    #[test]
    fn sanitize_messages_trims_large_tool_result_with_head_tail_marker() {
        let content = format!(
            "{}MIDDLE{}",
            "A".repeat(SESSION_TOOL_RESULT_MAX_BYTES),
            "Z".repeat(SESSION_TOOL_RESULT_MAX_BYTES)
        );
        let messages = vec![text_message_with_block(ContentBlock::ToolResult {
            tool_use_id: "toolu_1".to_string(),
            content,
            is_error: false,
        })];

        let sanitized = sanitize_messages_for_save(&messages);

        let ContentBlock::ToolResult { content, .. } = &sanitized[0].content[0] else {
            panic!("expected sanitized tool result");
        };
        assert!(content.contains("Session save trimmed tool result"));
        assert!(content.contains("omitted"));
        assert!(content.starts_with('A'));
        assert!(content.ends_with('Z'));
        assert!(content.len() < SESSION_TOOL_RESULT_MAX_BYTES);
    }

    #[test]
    fn sanitize_messages_replaces_large_image_with_metadata_note() {
        let source = code_cli_provider::ImageSource::base64(
            "image/png",
            "A".repeat(SESSION_IMAGE_INLINE_MAX_BASE64_BYTES + 1),
        );
        let messages = vec![text_message_with_block(ContentBlock::Image { source })];

        let sanitized = sanitize_messages_for_save(&messages);

        let ContentBlock::Text { text } = &sanitized[0].content[0] else {
            panic!("expected image metadata note");
        };
        assert!(text.contains("Image omitted from saved session"));
        assert!(text.contains("media_type=image/png"));
        assert!(text.contains("base64_bytes="));
    }

    #[test]
    fn sanitize_messages_keeps_small_image_inline() {
        let source = code_cli_provider::ImageSource::base64("image/png", "AAAA");
        let messages = vec![text_message_with_block(ContentBlock::Image {
            source: source.clone(),
        })];

        let sanitized = sanitize_messages_for_save(&messages);

        let ContentBlock::Image { source: saved } = &sanitized[0].content[0] else {
            panic!("expected inline image to remain an image");
        };
        assert_eq!(saved.data, source.data);
        assert_eq!(saved.media_type, source.media_type);
    }

    #[test]
    fn session_id_validation_accepts_safe_ids() {
        assert!(Session::is_valid_id("abc123"));
        assert!(Session::is_valid_id("550e8400-e29b-41d4-a716-446655440000"));
    }

    #[test]
    fn session_id_validation_rejects_path_like_ids() {
        for id in ["", "../x", "foo/bar", r"foo\bar", "a.b", "abc_def"] {
            assert!(!Session::is_valid_id(id), "{id} should be rejected");
            assert!(validate_session_id(id).is_err());
        }
    }

    #[test]
    fn load_rejects_invalid_ids_before_reading_disk() {
        let err = Session::load("../outside").unwrap_err();

        assert!(err.to_string().contains("Invalid session ID"));
    }

    #[test]
    fn save_rejects_invalid_ids_before_writing_disk() {
        let session = Session::new("../outside", "openai", "model", "cwd");

        let err = session.save().unwrap_err();

        assert!(err.to_string().contains("Invalid session ID"));
    }
}
