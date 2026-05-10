//! Stream disconnect handler. Salvages any partial streamed response into
//! the chat history and resets in-flight state so a follow-up turn starts
//! clean.

use crate::*;
use code_cli_core::query::TurnEvent;

pub(super) fn handle_stream_disconnected(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) {
    if !app.streaming_cache.response.is_empty() {
        app.messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: app.streaming_cache.response.clone(),
        });
        app.streaming_cache.response.clear();
    }
    app.streaming_cache.stable_len = 0;
    app.streaming_cache.stable_lines.clear();
    app.streaming_cache.stable_line_heights.clear();
    app.streaming_cache.render_state = crate::StreamRenderState::default();
    app.consensus_workflow = None;
    app.consensus_status = None;
    app.clear_pending_consensus_review();
    if app.ralph_loop.take().is_some() {
        app.push_system_msg(crate::i18n::t("msg.ralph.stopped", app.lang()).to_string());
    }
    app.is_streaming = false;
    app.stream_usage = None;
    app.clear_active_tools();
    app.pending_tool_inputs.clear();
    app.ask_user_rx = None;
    app.pending_ask_user = None;
    app.turn_tool_counts.clear();
    app.workspace.interrupt_active("stream disconnected");
    app.set_turn_notice(
        ActivityStatus::Interrupted,
        "Stopped",
        "Stream disconnected",
        Some(std::time::Duration::from_secs(6)),
    );
    *event_rx = None;
}
