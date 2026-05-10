//! Stream event draining and turn event dispatch.
//!
//! `drain_stream_events` is the entry point invoked by the TUI event loop;
//! the per-event handlers live in submodules so each can be reasoned about
//! and tested independently.

use crate::*;
use code_cli_core::query::TurnEvent;

mod disconnect;
mod file_change;
mod format_helpers;
mod text_delta;
mod tool_lifecycle;
mod turn_complete;

use disconnect::handle_stream_disconnected;
use text_delta::handle_text_delta;
use tool_lifecycle::{handle_tool_progress, handle_tool_result, handle_tool_start};
use turn_complete::handle_turn_complete;

pub(crate) fn drain_stream_events(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> bool {
    let rx = match event_rx {
        Some(rx) => rx,
        None => return false,
    };
    let mut got_events = false;
    loop {
        match rx.try_recv() {
            Ok(TurnEvent::TextDelta(text)) => {
                handle_text_delta(app, &text);
                got_events = true;
            }
            Ok(TurnEvent::ToolStart { id, name, input }) => {
                handle_tool_start(app, &id, &name, &input);
                got_events = true;
            }
            Ok(TurnEvent::ToolResult {
                tool_use_id,
                name,
                summary,
                content,
                is_error,
            }) => {
                handle_tool_result(app, &tool_use_id, &name, summary, content, is_error);
                got_events = true;
            }
            Ok(TurnEvent::ToolProgress(message)) => {
                handle_tool_progress(app, &message);
                got_events = true;
            }
            Ok(TurnEvent::UsageUpdated(usage)) => {
                app.stream_usage = Some(usage);
                got_events = true;
            }
            Ok(TurnEvent::TurnComplete { usage, metrics }) => {
                handle_turn_complete(app, event_rx, usage, metrics);
                got_events = true;
                break;
            }
            Ok(TurnEvent::Error(msg)) => {
                handle_error(app, msg);
                got_events = true;
            }
            Ok(TurnEvent::ThinkingDelta(text)) => {
                app.current_thinking.push_str(&text);
                got_events = true;
            }
            Ok(TurnEvent::RateLimits(snapshot)) => {
                app.stream_rate_limits = Some(snapshot);
                got_events = true;
            }
            Ok(TurnEvent::VerifyOutcome {
                command,
                iteration,
                max_iterations,
                outcome,
            }) => {
                handle_verify_outcome(app, command, iteration, max_iterations, outcome);
                got_events = true;
            }
            Ok(TurnEvent::WorktreeChanged { paths }) => {
                app.workspace.record_worktree_changed(&paths);
                app.push_system_msg(format_worktree_changed_message(&paths));
                got_events = true;
            }
            Ok(TurnEvent::ToolContextUpdated(tool_ctx)) => {
                handle_tool_context_updated(app, tool_ctx);
                got_events = true;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                handle_stream_disconnected(app, event_rx);
                break;
            }
        }
    }
    poll_oauth_snapshot(app);
    if got_events && app.auto_scroll {
        app.scroll = 0;
    }
    got_events
}

fn handle_error(app: &mut App, msg: String) {
    app.workspace.record_error(&msg);
    app.set_turn_notice(
        ActivityStatus::Error,
        "Needs attention",
        msg.clone(),
        Some(std::time::Duration::from_secs(10)),
    );
    let error_text = format!("\n\u{26A0} Error: {}\n", msg);
    app.streaming_cache.response.push_str(&error_text);
    // Render the error as a stable line and advance streaming_cache.stable_len so
    // the next frame's render_streaming_incremental cannot index past
    // streaming_cache.response. Without this, an Error mid-stream leaves stable_len
    // behind the new content boundary, and a follow-up clear-or-restart
    // sequence can produce a slice OOB.
    crate::render::render_streaming_content(
        &mut app.streaming_cache.render_state,
        &error_text,
        &mut app.streaming_cache.stable_lines,
    );
    app.streaming_cache.stable_len = app.streaming_cache.response.len();
}

fn handle_verify_outcome(
    app: &mut App,
    command: String,
    iteration: u32,
    max_iterations: u32,
    outcome: code_cli_core::verify::VerifyOutcome,
) {
    app.workspace
        .record_verify_outcome(&command, iteration, max_iterations, &outcome);
}

fn handle_tool_context_updated(app: &mut App, tool_ctx: code_cli_tools::ToolContext) {
    let snapshot = if let Ok(mut ctx) = app.engine.tool_ctx.try_write() {
        *ctx = tool_ctx;
        Some(ctx.clone())
    } else {
        None
    };
    if let (Some(cron), Some(snapshot)) = (&app.cron, snapshot) {
        cron.update_tool_context(snapshot);
    }
}

fn format_worktree_changed_message(paths: &[String]) -> String {
    let mut lines = vec![format!(
        "Detected workspace changes ({} file{}):",
        paths.len(),
        if paths.len() == 1 { "" } else { "s" }
    )];
    for path in paths.iter().take(8) {
        lines.push(format!("  - {path}"));
    }
    if paths.len() > 8 {
        lines.push(format!("  - ... and {} more", paths.len() - 8));
    }
    lines.push("Open /changes to inspect available diffs.".to_string());
    lines.join("\n")
}

/// Sample the OAuth quota polling watch channel and stamp `polled_rate_limits_at`
/// on transitions into `Active` or on payload updates. The watch borrow is
/// scoped — we never hold it across an await, only across cheap reads.
fn poll_oauth_snapshot(app: &mut App) {
    let Some(rx) = app.oauth_poll_rx.as_mut() else {
        return;
    };
    let changed = rx.has_changed().unwrap_or(false);
    let is_active = matches!(
        &*rx.borrow_and_update(),
        code_cli_provider::oauth_usage::PollSnapshot::Active(_)
    );
    let was_active = app.polled_rate_limits_at.is_some();
    if is_active && (changed || !was_active) {
        app.polled_rate_limits_at = Some(std::time::Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::format_worktree_changed_message;

    #[test]
    fn worktree_change_message_lists_paths_and_changes_hint() {
        let msg =
            format_worktree_changed_message(&["AGENTS.md".to_string(), "src/main.rs".to_string()]);
        assert!(msg.contains("Detected workspace changes (2 files):"));
        assert!(msg.contains("  - AGENTS.md"));
        assert!(msg.contains("Open /changes to inspect available diffs."));
    }
}
