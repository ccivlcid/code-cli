//! Turn completion handler. Tallies tokens/cost, appends the per-turn tool
//! summary card, finalises the assistant message, and resets streaming
//! buffers for the next turn.

use super::format_helpers::format_token_count;
use crate::tools_display::format_elapsed;
use crate::*;
use code_cli_core::query::ResponseMetrics;
use code_cli_core::query::TurnEvent;
use std::time::Duration;

pub(super) fn handle_turn_complete(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    usage: code_cli_provider::TokenUsage,
    metrics: ResponseMetrics,
) {
    app.current_thinking.clear();
    app.stream_usage = None;
    app.last_input_tokens = usage.input_tokens;
    app.last_output_tokens = usage.output_tokens;
    app.total_input_tokens += usage.input_tokens as u64;
    app.total_output_tokens += usage.output_tokens as u64;
    app.usage_windows = record_turn_usage(
        &app.provider_name,
        &app.provider_mode,
        &app.engine.model,
        &usage,
    );
    app.estimated_cost += code_cli_core::cost::estimate_cost(
        &app.engine.model,
        usage.input_tokens,
        usage.output_tokens,
    );
    app.clear_active_tools();
    let response_summary = format_response_metrics(app, &metrics);
    let usage_summary = format_usage_summary(&usage);
    let response_activity = format!("{} | {}", response_summary, usage_summary);
    app.workspace.record_response_metrics(&response_activity);
    let completion_notice = format!(
        "{} | {} | {}",
        append_tool_summary(app, &usage),
        response_summary,
        usage_summary
    );
    app.set_turn_notice(
        ActivityStatus::Success,
        "Completed",
        completion_notice,
        Some(std::time::Duration::from_secs(8)),
    );
    if app
        .consensus_status
        .as_ref()
        .is_some_and(|status| status.stage == ConsensusStage::Synthesizing)
    {
        let (completed, failed) = app
            .consensus_status
            .as_ref()
            .map(|status| (status.completed_agents, status.failed_agents))
            .unwrap_or_default();
        app.set_consensus_stage(
            ConsensusStage::Done,
            completed,
            failed,
            Some(std::time::Duration::from_secs(20)),
        );
    }
    app.pending_tool_inputs.clear();
    app.messages.push(ChatMessage {
        role: "assistant".to_string(),
        content: app.streaming_cache.response.clone(),
    });
    if let Some(start) = app.turn_start.take() {
        let elapsed = start.elapsed();
        if elapsed.as_secs() >= 2 {
            app.push_system_msg(format!(
                "Responded | {} | {}",
                response_summary, usage_summary
            ));
        }
    }
    let final_assistant_text = app
        .messages
        .last()
        .filter(|m| m.role == "assistant")
        .map(|m| m.content.clone());
    reset_streaming_state(app);
    app.is_streaming = false;
    *event_rx = None;
    app.ask_user_rx = None;
    app.pending_ask_user = None;
    if !app.auto_scroll {
        app.unseen_messages += 1;
    }
    // Ralph loop: if active, look for the DONE sentinel in the response and
    // either finish the loop or queue another "Continue" turn. Done before
    // the queued_message check so a manually queued message does not
    // pre-empt the loop's auto-continuation.
    if let Some(text) = final_assistant_text {
        crate::decision::update_pending_decision(app, &text);
        app.update_interview_question_from_response(&text);
        crate::maybe_continue_plan_pipeline(app, event_rx, &text);
        maybe_continue_ralph_loop(app, &text);
    }
    if app.queued_message.is_some() {
        app.queued_submit_frame = app.frame.wrapping_add(2);
    }
}

fn format_response_metrics(app: &App, metrics: &ResponseMetrics) -> String {
    let provider = if metrics.provider.is_empty() {
        app.provider_name.as_str()
    } else {
        metrics.provider.as_str()
    };
    let model = if metrics.model.is_empty() {
        app.engine.model.as_str()
    } else {
        metrics.model.as_str()
    };
    let total = format_elapsed(Duration::from_millis(metrics.total_ms));
    let first = metrics
        .first_response_ms
        .map(|ms| format_elapsed(Duration::from_millis(ms)))
        .unwrap_or_else(|| "n/a".to_string());
    let rate = metrics
        .output_tokens_per_second
        .map(|rate| format!("{rate:.1} tok/s"))
        .unwrap_or_else(|| "n/a".to_string());
    format!("{provider}/{model} | total {total} | first {first} | {rate}")
}

fn format_usage_summary(usage: &code_cli_provider::TokenUsage) -> String {
    let total = usage.input_tokens.saturating_add(usage.output_tokens);
    if total == 0 {
        return "usage n/a".to_string();
    }
    format!(
        "usage {} tok ({} in / {} out)",
        format_token_count(total),
        format_token_count(usage.input_tokens),
        format_token_count(usage.output_tokens)
    )
}

fn maybe_continue_ralph_loop(app: &mut App, response_text: &str) {
    let Some(state) = app.ralph_loop.as_mut() else {
        return;
    };
    if crate::commands::ralph::response_indicates_done(response_text) {
        let iteration = state.iteration;
        app.ralph_loop = None;
        app.push_system_msg(
            i18n::t("msg.ralph.done", app.lang()).replace("{n}", &iteration.to_string()),
        );
        return;
    }
    if state.iteration >= state.max_iterations {
        let max = state.max_iterations;
        app.ralph_loop = None;
        app.push_system_msg(
            i18n::t("msg.ralph.max_reached", app.lang()).replace("{n}", &max.to_string()),
        );
        return;
    }
    state.iteration = state.iteration.saturating_add(1);
    let prompt = crate::commands::ralph::build_continue_prompt(
        &state.task,
        state.iteration,
        state.max_iterations,
    );
    // Queue the next turn via PendingAction so it fires on the next event-
    // loop tick — the same plumbing aliases use, so streaming state is
    // fully reset before we start the new turn.
    app.pending_action = Some(PendingAction::AliasSubmit(prompt));
}

fn append_tool_summary(app: &mut App, usage: &code_cli_provider::TokenUsage) -> String {
    if app.turn_tool_counts.is_empty() {
        app.workspace.finish_turn(
            &app.turn_tool_counts,
            app.turn_start.map(|t| t.elapsed()),
            usage.input_tokens.saturating_add(usage.output_tokens),
        );
        return "response completed".to_string();
    }
    let verb_summary = format_turn_tool_summary(&app.turn_tool_counts);
    let total_tokens = usage.input_tokens.saturating_add(usage.output_tokens);
    let token_str = format_token_count(total_tokens);
    let time_str = app
        .turn_start
        .map(|t| format_elapsed(t.elapsed()))
        .unwrap_or_default();
    let summary = if time_str.is_empty() {
        format!("{} \u{00B7} {} tokens", verb_summary, token_str)
    } else {
        format!(
            "{} \u{00B7} {} tokens \u{00B7} {}",
            verb_summary, token_str, time_str
        )
    };
    // [tool-summary] marker triggers full-width background in the renderer.
    app.streaming_cache
        .response
        .push_str(&format!("\n[tool-summary]{}\n", summary));
    app.workspace.finish_turn(
        &app.turn_tool_counts,
        app.turn_start.map(|t| t.elapsed()),
        total_tokens,
    );
    app.turn_tool_counts.clear();
    verb_summary
}

fn reset_streaming_state(app: &mut App) {
    app.streaming_cache.response.clear();
    app.streaming_cache.stable_len = 0;
    app.streaming_cache.stable_lines.clear();
    app.streaming_cache.stable_line_heights.clear();
    app.streaming_cache.render_state = crate::StreamRenderState::default();
}

/// Format a one-line tool usage summary for the completed turn.
/// e.g., "Searched for 1 pattern, read 1 file, ran 2 bash commands"
fn format_turn_tool_summary(counts: &[(String, u32)]) -> String {
    const LABELS: &[(&str, &str, &str, &str)] = &[
        // (tool_name, verb, singular_noun, plural_noun)
        ("Grep", "Searched for", "pattern", "patterns"),
        ("Read", "read", "file", "files"),
        ("Write", "wrote", "file", "files"),
        ("Edit", "edited", "file", "files"),
        ("Bash", "ran", "bash command", "bash commands"),
        ("Glob", "globbed", "pattern", "patterns"),
        ("WebFetch", "fetched", "URL", "URLs"),
        ("WebSearch", "searched", "query", "queries"),
    ];
    let parts: Vec<String> = counts
        .iter()
        .map(|(name, count)| {
            if let Some((_, verb, sg, pl)) = LABELS.iter().find(|(n, ..)| *n == name) {
                let noun = if *count == 1 { sg } else { pl };
                format!("{} {} {}", verb, count, noun)
            } else if *count == 1 {
                format!("used {}", name)
            } else {
                format!("used {} \u{00D7}{}", name, count)
            }
        })
        .collect();
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_summary_shows_in_out_breakdown() {
        let usage = code_cli_provider::TokenUsage {
            input_tokens: 154_900,
            output_tokens: 781,
            cache_read_tokens: None,
            cache_creation_tokens: None,
        };

        assert_eq!(
            format_usage_summary(&usage),
            "usage 155.7k tok (154.9k in / 781 out)"
        );
    }

    #[test]
    fn usage_summary_marks_missing_usage() {
        let usage = code_cli_provider::TokenUsage::default();

        assert_eq!(format_usage_summary(&usage), "usage n/a");
    }
}
