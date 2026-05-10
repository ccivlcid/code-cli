//! Streaming-mode key handler.

use super::shared::{
    enter_inserts_newline, handle_input_editing, handle_scroll_key, handle_workspace_key,
};
use crate::{
    ActivityStatus, App, ChatMessage, ConversationSearch, StreamRenderState, handle_slash_command,
    open_mention_picker, update_menu,
};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_streaming(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    if handle_workspace_key(app, key) {
        return None;
    }
    match key.code {
        KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
            cancel_streaming(app, event_rx)
        }
        KeyCode::Esc => cancel_streaming(app, event_rx),
        KeyCode::Char('o') if key.modifiers == KeyModifiers::CONTROL => {
            app.tools_collapsed = !app.tools_collapsed;
        }
        KeyCode::Char('t') if key.modifiers == KeyModifiers::CONTROL => {
            app.open_tool_output_viewer();
        }
        KeyCode::Char('f') if key.modifiers == KeyModifiers::CONTROL => {
            // Streaming mode opens the search state without computing a scroll
            // offset; normal mode jumps to the first match on the next keypress.
            stage_pending_search(app);
        }
        KeyCode::Char('/')
            if (key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT)
                && app.input.is_empty() =>
        {
            app.input_insert('/');
            update_menu(app);
            app.menu_visible = true;
        }
        KeyCode::Char('@')
            if key.modifiers == KeyModifiers::NONE || key.modifiers == KeyModifiers::SHIFT =>
        {
            app.input_insert('@');
            open_mention_picker(app);
        }
        KeyCode::Enter
            if key.modifiers == KeyModifiers::NONE && app.consume_paste_submit_guard() => {}
        KeyCode::Enter if key.modifiers == KeyModifiers::NONE && app.input.starts_with('/') => {
            return run_streaming_slash_command(app);
        }
        KeyCode::Enter if key.modifiers == KeyModifiers::NONE && !app.input.is_empty() => {
            queue_input_message(app);
        }
        KeyCode::Enter if enter_inserts_newline(key) => {
            app.input_insert('\n');
        }
        _ => {
            if !handle_scroll_key(app, key.code, 15) {
                handle_input_editing(app, key);
            }
        }
    }
    None
}

fn stage_pending_search(app: &mut App) {
    app.conversation_search = Some(ConversationSearch {
        query: String::new(),
        matches: Vec::new(),
        selected: 0,
    });
}

fn queue_input_message(app: &mut App) {
    if app.queued_message.is_some() {
        app.toast = Some(crate::Toast::new(
            "A message is already queued. Wait for the current response to complete.".to_string(),
            std::time::Duration::from_secs(2),
        ));
        return;
    }
    // Expand `[Pasted text #N …]` placeholders before stashing the queued
    // message — the chunks die with `input_clear` and would otherwise leave
    // dangling placeholders in the queued text.
    app.queued_message = Some(crate::app::input::expand_paste_placeholders(
        &app.input,
        &app.pasted_chunks,
    ));
    app.input_clear();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: "Message queued. Will be sent after current response completes.".to_string(),
    });
}

fn run_streaming_slash_command(app: &mut App) -> Option<Result<()>> {
    let input = app.input.clone();
    app.input_clear();
    app.menu_visible = false;

    if !can_run_streaming_slash_command(&input) {
        app.push_system_msg(
            "Slash commands are paused while a response is streaming. Wait for it to finish or press Esc to stop it.".to_string(),
        );
        return None;
    }

    app.input_history.push(input.clone());
    if handle_slash_command(app, &input) {
        Some(Ok(()))
    } else {
        None
    }
}

fn can_run_streaming_slash_command(input: &str) -> bool {
    let mut parts = input.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("");
    // `/whisper` and `/talk` are explicitly designed to run during a streaming
    // response — whisper just queues the next message, talk cancels and queues
    // — so they live in the same allowlist as exit/ralph-control.
    matches!(cmd, "/exit" | "/quit" | "/whisper" | "/talk")
        || (cmd == "/ralph" && matches!(arg, "stop" | "status"))
}

pub(crate) fn cancel_streaming(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) {
    app.engine.cancel();
    if !app.streaming_cache.response.is_empty() {
        app.streaming_cache
            .response
            .push_str("\n\u{26A0} Interrupted by user.\n");
        app.messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: app.streaming_cache.response.clone(),
        });
    }
    app.streaming_cache.response.clear();
    app.current_thinking.clear();
    app.streaming_cache.stable_len = 0;
    app.streaming_cache.stable_lines.clear();
    app.streaming_cache.stable_line_heights.clear();
    app.streaming_cache.render_state = StreamRenderState::default();
    app.consensus_workflow = None;
    app.consensus_status = None;
    app.clear_pending_consensus_review();
    if app.ralph_loop.take().is_some() {
        app.push_system_msg(crate::i18n::t("msg.ralph.stopped", app.lang()).to_string());
    }
    crate::restore_plan_pipeline_runtime(app);
    app.is_streaming = false;
    app.stream_usage = None;
    app.clear_active_tools();
    app.turn_start = None;
    app.turn_tool_counts.clear();
    app.pending_tool_inputs.clear();
    app.perm_rx = None;
    app.pending_permission = None;
    app.ask_user_rx = None;
    app.pending_ask_user = None;
    app.set_turn_notice(
        ActivityStatus::Interrupted,
        "Stopped",
        "Interrupted by user",
        Some(std::time::Duration::from_secs(5)),
    );
    *event_rx = None;
    app.workspace.interrupt_active("interrupted by user");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_slash_commands_only_allow_exit_and_interjections() {
        assert!(can_run_streaming_slash_command("/exit"));
        assert!(can_run_streaming_slash_command("/quit"));
        assert!(!can_run_streaming_slash_command("/clear"));
        assert!(!can_run_streaming_slash_command("/compact"));
        assert!(can_run_streaming_slash_command("/ralph stop"));
        assert!(can_run_streaming_slash_command("/ralph status"));
        assert!(!can_run_streaming_slash_command("/ralph fix bug"));
        assert!(!can_run_streaming_slash_command("/alias"));
    }

    #[test]
    fn streaming_allowlist_includes_whisper_and_talk() {
        assert!(can_run_streaming_slash_command(
            "/whisper hold this thought"
        ));
        assert!(can_run_streaming_slash_command("/talk redirect now"));
        assert!(can_run_streaming_slash_command("/whisper"));
        assert!(can_run_streaming_slash_command("/talk"));
    }
}
