//! Pending-action handlers for session save/load/list operations.

use std::collections::HashMap;

use code_cli_core::{Session, engine::SessionLoadReport};
use code_cli_provider::{ContentBlock, Role};

use crate::{App, ChatMessage, SYM_BULLET, ToolOutputRecord, i18n, tool_output_record};

pub(super) async fn pending_save_session(app: &mut App) {
    let provider_name = app.provider_name.clone();
    let model = app.engine.model.clone();
    let cwd = app.cwd.clone();
    let tool_counts = app.session_tool_counts.clone();
    let grep_before_graph = app.grep_before_graph_in_turn;
    match app
        .engine
        .save_session(
            &provider_name,
            &model,
            &cwd,
            &tool_counts,
            grep_before_graph,
        )
        .await
    {
        Ok(()) => app.push_system_msg(i18n::t("msg.session_saved", app.lang()).to_string()),
        Err(e) => app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.session_save_failed", app.lang()),
            e
        )),
    }
}

pub(super) async fn pending_load_session(app: &mut App, id: &str) {
    match Session::resume(id) {
        Ok(session) => load_session_ok(app, id, session).await,
        Err(e) => app.push_system_msg(format!(
            "{} '{}': {}",
            i18n::t("msg.session_load_failed", app.lang()),
            id,
            e
        )),
    }
}

async fn load_session_ok(app: &mut App, id: &str, session: Session) {
    let msg_count = session.messages.len();
    let tool_names = session_tool_names(&session);
    let report = app.engine.load_session(&session).await;
    if report.cwd_changed && !session.cwd.is_empty() {
        app.cwd = session.cwd.clone();
    }
    app.reset_workspace_runtime();
    app.session_tool_counts = session
        .tool_use_count
        .iter()
        .map(|(name, count)| (name.clone(), *count))
        .collect();
    app.grep_before_graph_in_turn = session.grep_before_graph_in_turn;
    // Pending /plan --review state is conversation-scoped — drop it so the
    // resumed session does not /run a synthesis that targets the prior turn's
    // task.
    app.clear_pending_consensus_review();
    crate::commands::refresh_undo_pending_count(app);
    app.messages = session_chat_messages(&session, &tool_names);
    app.render_cache.lines.clear();
    for output in session_tool_outputs(&session, &tool_names) {
        app.push_tool_output(output);
    }
    app.jump_to_bottom();
    app.push_system_msg(format!(
        "{} {} ({} {}).",
        i18n::t("msg.session_resumed", app.lang()),
        id,
        msg_count,
        i18n::t("msg.messages_loaded", app.lang())
    ));
    if let Some(message) = session_load_metadata_message(&report, &session) {
        app.push_system_msg(message);
    }
}

pub(super) fn session_load_metadata_message(
    report: &SessionLoadReport,
    session: &Session,
) -> Option<String> {
    let mut parts = Vec::new();
    if report.cwd_changed {
        parts.push(format!("cwd: {}", session.cwd));
    }
    if report.model_changed {
        parts.push(format!("model: {}", session.model));
    }
    if let Some((current, saved)) = &report.provider_mismatch {
        parts.push(format!(
            "provider mismatch: current {current}, saved {saved}"
        ));
    }
    if let Some((current, saved)) = &report.model_mismatch {
        parts.push(format!("model kept: current {current}, saved {saved}"));
    }
    (!parts.is_empty()).then(|| format!("Session metadata: {}", parts.join("; ")))
}

pub(super) fn pending_list_sessions(app: &mut App) {
    match Session::list() {
        Ok(sessions) if sessions.is_empty() => {
            app.push_system_msg(i18n::t("msg.no_saved_sessions", app.lang()).to_string());
        }
        Ok(sessions) => {
            let lines: Vec<String> = sessions
                .iter()
                .map(|s| {
                    format!(
                        "  {} \u{2014} {} {} \u{2502} {} \u{2502} {}",
                        s.id,
                        s.message_count,
                        i18n::t("msg.messages_short", app.lang()),
                        s.updated_at.format("%Y-%m-%d %H:%M"),
                        s.cwd,
                    )
                })
                .collect();
            app.push_system_msg(format!(
                "{} ({}):\n{}\n\n{}",
                i18n::t("msg.saved_sessions", app.lang()),
                sessions.len(),
                lines.join("\n"),
                i18n::t("msg.use_resume_to_restore", app.lang())
            ));
        }
        Err(e) => app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.session_list_failed", app.lang()),
            e
        )),
    }
}

pub(super) fn session_chat_messages(
    session: &Session,
    tool_names: &HashMap<String, String>,
) -> Vec<ChatMessage> {
    let mut messages = Vec::new();
    for msg in &session.messages {
        let mut parts = Vec::new();
        for block in &msg.content {
            push_block_part(&mut parts, block, tool_names);
        }
        if !parts.is_empty() {
            messages.push(ChatMessage {
                role: match &msg.role {
                    Role::User => "user",
                    Role::Assistant => "assistant",
                }
                .to_string(),
                content: parts.join("\n"),
            });
        }
    }
    messages
}

fn push_block_part(
    parts: &mut Vec<String>,
    block: &ContentBlock,
    tool_names: &HashMap<String, String>,
) {
    match block {
        ContentBlock::Text { text } => parts.push(text.clone()),
        ContentBlock::Image { source } => {
            let raw_bytes = source.data.len().saturating_mul(3) / 4;
            parts.push(format!(
                "{} image: {} ({} bytes)",
                SYM_BULLET, source.media_type, raw_bytes
            ));
        }
        ContentBlock::ToolUse { name, input, .. } => {
            parts.push(format!("{} {} {}", SYM_BULLET, name, compact_json(input)));
        }
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => {
            let name = tool_names
                .get(tool_use_id)
                .map(String::as_str)
                .unwrap_or("tool");
            let status = if *is_error { "error" } else { "result" };
            parts.push(format!(
                "{} {} {}: {}",
                SYM_BULLET,
                name,
                status,
                first_line(content)
            ));
        }
    }
}

pub(super) fn session_tool_outputs(
    session: &Session,
    tool_names: &HashMap<String, String>,
) -> Vec<ToolOutputRecord> {
    session
        .messages
        .iter()
        .flat_map(|msg| msg.content.iter())
        .filter_map(|block| match block {
            ContentBlock::ToolResult {
                tool_use_id,
                content,
                is_error,
            } => {
                let name = tool_names
                    .get(tool_use_id)
                    .cloned()
                    .unwrap_or_else(|| "tool".to_string());
                Some(tool_output_record(
                    name,
                    first_line(content),
                    content.clone(),
                    *is_error,
                    Some(tool_use_id.clone()),
                ))
            }
            _ => None,
        })
        .collect()
}

pub(super) fn session_tool_names(session: &Session) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for msg in &session.messages {
        for block in &msg.content {
            if let ContentBlock::ToolUse { id, name, .. } = block {
                names.insert(id.clone(), name.clone());
            }
        }
    }
    names
}

pub(super) fn first_line(content: &str) -> String {
    content
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(120)
        .collect()
}

pub(super) fn compact_json(value: &serde_json::Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
    if text.chars().count() <= 120 {
        text
    } else {
        format!("{}...", text.chars().take(117).collect::<String>())
    }
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_core::engine::SessionLoadReport;

    #[test]
    fn session_load_metadata_message_reports_changes() {
        let session = Session::new("session-1", "saved-provider", "saved-model", "C:/repo");
        let report = SessionLoadReport {
            cwd_changed: true,
            model_changed: true,
            provider_mismatch: Some(("current-provider".to_string(), "saved-provider".to_string())),
            model_mismatch: Some(("current-model".to_string(), "saved-model".to_string())),
            ..Default::default()
        };
        let message = session_load_metadata_message(&report, &session).unwrap();
        assert!(message.contains("cwd: C:/repo"));
        assert!(message.contains("model: saved-model"));
        assert!(message.contains("provider mismatch"));
        assert!(message.contains("model kept"));
    }
}
