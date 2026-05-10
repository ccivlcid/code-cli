use crate::commands::PenPrepOutcome;
use crate::{
    App, BackgroundResult, ChatMessage, PendingAction, PendingAskUser, PendingPermission, i18n,
};

/// Drain pen-edit's transient status channel into chat as system messages.
///
/// This intentionally does NOT call `app.finish_background()` — that helper
/// also nulls `perm_rx` / `pending_permission`, which would race with the
/// Managed-CLI permission preflight kicked off by the `HiddenSubmit` turn
/// `/pen-edit` queues right after browser-open, and silently deny the
/// prompt before the popup could surface. On disconnect we just clear
/// our own field; turn-state stays untouched.
pub(crate) fn poll_pen_events(app: &mut App) {
    loop {
        let Some(rx) = app.bg_tasks.pen_event_rx.as_mut() else {
            return;
        };
        match rx.try_recv() {
            Ok(line) => {
                app.push_system_msg(line);
                if app.auto_scroll {
                    app.scroll = 0;
                }
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => return,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                app.bg_tasks.pen_event_rx = None;
                return;
            }
        }
    }
}

/// Receive the prep-pipeline verdict from `/pen-edit`. `Ready` queues
/// the (already-templated) hidden-submit prompt; `Failed` surfaces the
/// reason and never submits. Either path drops the receiver so a stray
/// later message can't reopen the loop.
pub(crate) fn poll_pen_prep(app: &mut App) {
    let outcome = {
        let Some(rx) = app.bg_tasks.pen_prep_rx.as_mut() else {
            return;
        };
        match rx.try_recv() {
            Ok(o) => o,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => return,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                app.bg_tasks.pen_prep_rx = None;
                app.bg_tasks.pen_prep_cancel = None;
                return;
            }
        }
    };
    app.bg_tasks.pen_prep_rx = None;
    // Pipeline finished (or self-cancelled). Drop the token so the next
    // `/pen-edit` doesn't think a stale task is still running.
    app.bg_tasks.pen_prep_cancel = None;
    match outcome {
        PenPrepOutcome::Ready { prompt, display } => {
            app.pending_action = Some(PendingAction::HiddenSubmit { prompt, display });
        }
        PenPrepOutcome::Failed(msg) => {
            app.push_system_msg(msg);
            if app.auto_scroll {
                app.scroll = 0;
            }
        }
    }
}

pub(crate) fn poll_background_tasks(app: &mut App) {
    loop {
        let result = match app.bg_tasks.general_rx.as_mut() {
            Some(rx) => rx.try_recv(),
            None => return,
        };

        match result {
            Ok(BackgroundResult::Compacted(Ok((before, after)))) => {
                let saved = before.saturating_sub(after);
                app.push_system_msg(format!(
                    "{} ~{} {} ({} \u{2192} {}).",
                    i18n::t("msg.compact_done", app.lang()),
                    saved,
                    i18n::t("msg.tokens_saved", app.lang()),
                    before,
                    after
                ));
                app.finish_background();
                return;
            }
            Ok(BackgroundResult::Compacted(Err(e))) => {
                app.push_system_msg(format!(
                    "{}: {}",
                    i18n::t("msg.compact_failed", app.lang()),
                    e
                ));
                // Suppress the success-shaped "✓ ..." auto-toast that
                // `finish_background()` would otherwise emit for what is
                // actually a failure path; the explicit error message above
                // is the right user signal.
                app.bg_tasks.general_label.clear();
                app.finish_background();
                return;
            }
            Ok(BackgroundResult::CompactionSkipped) => {
                app.push_system_msg(
                    i18n::t("msg.compaction_skipped_changed", app.lang()).to_string(),
                );
                app.finish_background();
                return;
            }
            Ok(BackgroundResult::ProgressMessage(msg)) => {
                app.push_system_msg(msg);
                if app.auto_scroll {
                    app.scroll = 0;
                }
            }
            Ok(BackgroundResult::SwarmProgress(event)) => {
                app.update_swarm_status(&event);
                app.push_system_msg(format_swarm_progress_event(&event));
                if app.auto_scroll {
                    app.scroll = 0;
                }
            }
            Ok(BackgroundResult::SwarmDone {
                summary,
                log,
                results,
                completed_count,
                failed_count,
            }) => {
                let workflow = app.consensus_workflow.take();
                if let Some(workflow) = &workflow {
                    app.set_consensus_stage(
                        crate::ConsensusStage::Collecting,
                        completed_count,
                        failed_count,
                        None,
                    );
                    app.push_system_msg(consensus_display_message(
                        workflow,
                        &summary,
                        &results,
                        completed_count,
                        failed_count,
                    ));
                } else {
                    app.finish_swarm_status(
                        completed_count,
                        failed_count,
                        std::time::Duration::from_secs(20),
                    );
                    app.push_system_msg(swarm_done_display_message(
                        app.lang(),
                        &summary,
                        &log,
                        &results,
                        completed_count,
                        failed_count,
                    ));
                }
                app.finish_background();
                // ralplan stage 2: if a consensus workflow (`/plan` or
                // `/debug`) spawned this swarm, queue a synthesis-and-execute
                // submit. The synthesis prompt is per-kind so plan asks for a
                // unified execution plan and debug asks for a unified
                // hypothesis + fix. Fires on the next event-loop iteration.
                if let Some(workflow) = workflow {
                    if failed_count > 0 || completed_count == 0 {
                        app.set_consensus_stage(
                            crate::ConsensusStage::Failed,
                            completed_count,
                            failed_count,
                            Some(std::time::Duration::from_secs(20)),
                        );
                        app.push_system_msg(format!(
                            "Consensus stopped: {completed_count} agent(s) completed, {failed_count} failed. Review the results above and retry after fixing the blocker."
                        ));
                        return;
                    }
                    // Inline the actual sub-agent outputs into the synthesis
                    // prompt. They were displayed via `push_system_msg`
                    // above for the user, but system messages don't
                    // necessarily land in the engine's next-turn context —
                    // the synthesizer would otherwise have to invent a
                    // consensus from a description ("three sub-agents
                    // drafted plans") rather than the plans themselves.
                    let stage_msg = match &workflow {
                        crate::ConsensusWorkflow::Plan(_) => {
                            "\u{25B6} Plan stage 2/3: synthesizing and executing unified plan"
                        }
                        crate::ConsensusWorkflow::Debug(_) => {
                            "\u{25B6} Debug stage 2/3: synthesizing diagnosis and fix"
                        }
                    };
                    let synthesis = build_consensus_synthesis_prompt(&workflow, &results);
                    // `/plan --review` pauses the auto-submit and asks the
                    // user to confirm with `/run` (or discard with
                    // `/cancel-plan`). Only honoured for the Plan workflow
                    // — Debug auto-fixes by design. Reset the flag either
                    // way so a subsequent default `/plan` is unaffected.
                    let review_gate = app.consensus_review_mode
                        && matches!(workflow, crate::ConsensusWorkflow::Plan(_));
                    app.consensus_review_mode = false;
                    if review_gate {
                        app.pending_consensus_synthesis = Some(synthesis);
                        // Capture the task so /replan can rebuild a /plan
                        // call without forcing the user to retype it.
                        app.pending_consensus_task = match &workflow {
                            crate::ConsensusWorkflow::Plan(task) => Some(task.clone()),
                            _ => None,
                        };
                        app.set_consensus_stage(
                            crate::ConsensusStage::Done,
                            completed_count,
                            failed_count,
                            Some(std::time::Duration::from_secs(20)),
                        );
                        app.set_turn_notice(
                            crate::ActivityStatus::Info,
                            "Plan ready for approval",
                            "Run /run to execute, /cancel-plan to discard",
                            None,
                        );
                        app.push_system_msg(format!(
                            "{}\n{}",
                            stage_msg,
                            i18n::t("msg.plan.awaiting_run", app.lang())
                        ));
                    } else {
                        app.push_system_msg(stage_msg.to_string());
                        app.set_consensus_stage(
                            crate::ConsensusStage::Synthesizing,
                            completed_count,
                            failed_count,
                            None,
                        );
                        app.set_turn_notice(
                            crate::ActivityStatus::Running,
                            "Synthesizing consensus",
                            "Preparing the unified execution turn",
                            None,
                        );
                        app.pending_action = Some(PendingAction::AliasSubmit(synthesis));
                    }
                }
                return;
            }
            Ok(BackgroundResult::SwarmFailed(e)) => {
                app.push_system_msg(format!(
                    "{}: {}",
                    i18n::t("msg.swarm_failed", app.lang()),
                    e
                ));
                // Suppress the success-shaped "✓ ..." auto-toast on a
                // failure path; the explicit error message above is the
                // right user signal.
                app.bg_tasks.general_label.clear();
                app.finish_background();
                // Drop any in-flight consensus workflow — synthesis with no
                // sub-agent output would just nag the model with an empty prompt.
                app.consensus_workflow = None;
                app.clear_pending_consensus_review();
                app.finish_swarm_status(0, 1, std::time::Duration::from_secs(20));
                app.set_consensus_stage(
                    crate::ConsensusStage::Failed,
                    0,
                    1,
                    Some(std::time::Duration::from_secs(20)),
                );
                return;
            }
            Ok(BackgroundResult::McpDone { config, message }) => {
                if let Some(config) = config {
                    app.config = *config;
                    match app.config.save() {
                        Ok(()) => {
                            app.toast = Some(crate::Toast::new(
                                "settings saved".to_string(),
                                std::time::Duration::from_secs(2),
                            ))
                        }
                        Err(e) => app.push_system_msg(format!("MCP updated but save failed: {e}")),
                    }
                }
                app.push_system_msg(message);
                app.finish_background();
                return;
            }
            Ok(BackgroundResult::McpFailed(e)) => {
                app.push_system_msg(format!("MCP failed: {e}"));
                // Failure path — suppress the success-shaped auto-toast.
                app.bg_tasks.general_label.clear();
                app.finish_background();
                return;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => return,
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                app.push_system_msg(background_disconnected_message(
                    &app.bg_tasks.general_label,
                    app.lang(),
                ));
                // Channel disconnect is a failure mode (worker died); the
                // explicit message above is the right user signal so suppress
                // the success-shaped auto-toast.
                app.bg_tasks.general_label.clear();
                app.finish_background();
                return;
            }
        }
    }
}

fn format_swarm_progress_event(event: &code_cli_core::swarm::SwarmProgressEvent) -> String {
    event.display_message()
}

fn swarm_done_display_message(
    lang: &str,
    summary: &str,
    log: &str,
    results: &str,
    completed_count: usize,
    failed_count: usize,
) -> String {
    let mut message = format!(
        "{}\n{}",
        i18n::t("msg.swarm_complete", lang),
        analysis_result_card(
            summary,
            completed_count,
            failed_count,
            "Review sub-agent evidence below before acting on the result."
        )
    );
    let cards = consensus_result_cards(results);
    push_swarm_result_section(&mut message, results, &cards);
    message.push_str(&format!("\n\n{}:\n{}", i18n::t("msg.progress", lang), log));
    message
}

fn push_swarm_result_section(message: &mut String, results: &str, cards: &[String]) {
    if !cards.is_empty() {
        message.push_str(&format!("\n\nSub-agent Results:\n{}", cards.join("\n\n")));
    } else if !results.trim().is_empty() {
        message.push_str("\n\nSub-agent Results:\n");
        message.push_str(results);
    }
}

fn consensus_display_message(
    workflow: &crate::ConsensusWorkflow,
    summary: &str,
    results: &str,
    completed_count: usize,
    failed_count: usize,
) -> String {
    let (title, section, next) = match workflow {
        crate::ConsensusWorkflow::Plan(_) => (
            "\u{2713} Plan consensus collected",
            "Sub-agent Consensus",
            "Next: synthesizing a unified plan and executing it.",
        ),
        crate::ConsensusWorkflow::Debug(_) => (
            "\u{2713} Debug consensus collected",
            "Sub-agent Consensus",
            "Next: synthesizing a diagnosis, verifying, and applying the fix.",
        ),
    };
    let mut message = format!(
        "{title}\n{}",
        analysis_result_card(summary, completed_count, failed_count, next)
    );
    let cards = consensus_result_cards(results);
    if !cards.is_empty() {
        message.push_str(&format!("\n\n{section}:\n{}", cards.join("\n\n")));
    }
    message.push_str("\n\n");
    message.push_str(&decision_trace_preview(workflow));
    message
}

fn analysis_result_card(
    summary: &str,
    completed_count: usize,
    failed_count: usize,
    next: &str,
) -> String {
    format!(
        "\u{256D}\u{2500} Analysis Result \u{2500}\n\
         \u{2502} Status: evidence collected from sub-agents\n\
         \u{2502} Agents: {completed_count} completed, {failed_count} failed\n\
         \u{2502} Summary: {}\n\
         \u{2502} {next}\n\
         \u{2570}\u{2500}",
        code_cli_core::compaction::truncate_utf8(summary, 120)
    )
}

fn decision_trace_preview(workflow: &crate::ConsensusWorkflow) -> String {
    let chosen = match workflow {
        crate::ConsensusWorkflow::Plan(_) => "chosen implementation plan",
        crate::ConsensusWorkflow::Debug(_) => "chosen diagnosis and fix",
    };
    format!(
        "\u{256D}\u{2500} Decision Trace \u{2500}\n\
         \u{2502} Agreement: synthesized from the sub-agent evidence above\n\
         \u{2502} Disagreement: must be called out before execution\n\
         \u{2502} Chosen path: final answer will name the {chosen}\n\
         \u{2570}\u{2500}"
    )
}

fn build_consensus_synthesis_prompt(workflow: &crate::ConsensusWorkflow, results: &str) -> String {
    match workflow {
        crate::ConsensusWorkflow::Plan(task) => plan_synthesis_prompt(task, results),
        crate::ConsensusWorkflow::Debug(bug) => debug_synthesis_prompt(bug, results),
    }
}

fn plan_synthesis_prompt(task: &str, results: &str) -> String {
    format!(
        "{}\n\nOriginal task: {task}\n\nSub-agent plans:\n{results}",
        synthesis_output_contract(
            "planning",
            "synthesize a single unified implementation plan, then execute it using the available tools"
        )
    )
}

fn debug_synthesis_prompt(bug: &str, results: &str) -> String {
    format!(
        "{}\n\nBug: {bug}\n\nSub-agent hypotheses:\n{results}",
        synthesis_output_contract(
            "debugging",
            "synthesize a single unified diagnosis, verify with reads/runs, then apply the fix"
        )
    )
}

fn synthesis_output_contract(kind: &str, instruction: &str) -> String {
    format!(
        "Three read-only {kind} sub-agents produced the quoted outputs below. \
         First show the user an analysis block with exactly these sections: \
         `Analysis Result`, `Sub-agent Consensus`, and `Decision Trace`. \
         Include final decision, confidence, agreement, disagreement, adopted evidence, \
         rejected alternatives, risk, and verification plan. Then {instruction}."
    )
}

fn consensus_result_cards(results: &str) -> Vec<String> {
    let entries = consensus_result_entries(results);
    let total = entries.len();
    entries
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| parse_consensus_result_card(entry, idx + 1, total))
        .collect()
}

fn consensus_result_entries(results: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for line in results.lines() {
        let is_header = consensus_header_label(line.trim()).is_some();
        if is_header && !current.is_empty() {
            entries.push(current.join("\n"));
            current.clear();
        }
        current.push(line.to_string());
    }
    if !current.is_empty() {
        entries.push(current.join("\n"));
    }
    entries
}

fn parse_consensus_result_card(entry: &str, index: usize, total: usize) -> Option<String> {
    let mut lines = entry.lines();
    let header = lines.next()?.trim();
    let label = consensus_header_label(header)?;
    let summary_lines = lines
        .filter_map(clean_consensus_summary_line)
        .take(3)
        .collect::<Vec<_>>();
    let count = if total == 0 {
        String::new()
    } else {
        format!("{index}/{total} ")
    };
    if summary_lines.is_empty() {
        return Some(format!(
            "\u{250C}\u{2500} {count}{label}\n\u{2514}\u{2500} (no visible output)"
        ));
    }
    let mut card = format!("\u{250C}\u{2500} {count}{label}");
    for line in summary_lines {
        card.push_str("\n\u{2502} ");
        card.push_str(&line);
    }
    card.push_str("\n\u{2514}\u{2500}");
    Some(card)
}

fn consensus_header_label(header: &str) -> Option<String> {
    let after_bracket = header.split_once("] ")?.1;
    let label = after_bracket
        .rsplit_once(" (")
        .map(|(label, _)| label)
        .unwrap_or(after_bracket)
        .trim();
    if label.is_empty() {
        None
    } else {
        Some(label.to_string())
    }
}

fn clean_consensus_summary_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_marker = trimmed
        .trim_start_matches(|c: char| {
            matches!(
                c,
                '-' | '*' | '>' | '#' | '`' | ' ' | '\t' | '0'..='9' | '.' | ')'
            )
        })
        .trim();
    if without_marker.is_empty() {
        None
    } else {
        Some(code_cli_core::compaction::truncate_utf8(
            without_marker,
            120,
        ))
    }
}

fn background_disconnected_message(label: &str, lang: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        i18n::t("msg.background_stopped", lang).to_string()
    } else {
        let prefix = i18n::t("msg.background_stopped", lang).trim_end_matches('.');
        format!("{}: {}", prefix, label)
    }
}

pub(crate) fn poll_cron_tasks(app: &mut App) {
    let lang = app.lang().to_string();
    let rx = match &mut app.bg_tasks.cron_rx {
        Some(rx) => rx,
        None => return,
    };
    while let Ok(result) = rx.try_recv() {
        let icon = if result.is_error {
            "\u{2717}"
        } else {
            "\u{2713}"
        };
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!(
                "[{} {}] {} {}\n{}",
                i18n::t("msg.cron", &lang),
                icon,
                result.task_name,
                result.task_id,
                result.output
            ),
        });
        if app.auto_scroll {
            app.scroll = 0;
        }
    }
}

pub(crate) fn poll_permissions(app: &mut App) {
    if app.pending_permission.is_none()
        && let Some(rx) = &mut app.perm_rx
        && let Ok(prompt) = rx.try_recv()
    {
        app.workspace
            .record_permission_requested(&prompt.tool_name, &prompt.input_summary);

        // Notification hook — a permission request is the canonical "user
        // attention required" event in our system. Spawn so polling stays sync.
        let hooks = app.engine.hooks.clone();
        let (session_id, cwd) = match app.engine.tool_ctx.try_read() {
            Ok(ctx) => (ctx.session_id.clone(), ctx.cwd.display().to_string()),
            Err(_) => (String::new(), String::new()),
        };
        let prompt_text = format!(
            "Permission requested for {}: {}",
            &prompt.tool_name, &prompt.input_summary
        );
        tokio::spawn(async move {
            hooks
                .fire(
                    code_cli_core::hooks::HookEvent::Notification,
                    &code_cli_core::hooks::HookContext {
                        session_id: Some(session_id),
                        cwd: Some(cwd),
                        prompt: Some(prompt_text),
                        ..Default::default()
                    },
                )
                .await;
        });

        app.pending_permission = Some(PendingPermission {
            tool_name: prompt.tool_name,
            description: prompt.description,
            input_summary: prompt.input_summary,
            payload: prompt.payload,
            response_tx: prompt.response_tx,
            selected: 0,
        });
    }
}

pub(crate) fn poll_ask_user_prompts(app: &mut App) {
    if app.pending_ask_user.is_none()
        && let Some(rx) = &mut app.ask_user_rx
        && let Ok(prompt) = rx.try_recv()
    {
        let mut content = format!("Question from AskUser:\n{}", prompt.question);
        if !prompt.options.is_empty() {
            content.push_str("\n\nOptions:");
            for (idx, option) in prompt.options.iter().enumerate() {
                content.push_str(&format!("\n  {}. {}", idx + 1, option));
            }
        }
        app.messages.push(ChatMessage {
            role: "assistant".to_string(),
            content,
        });
        app.pending_ask_user = Some(PendingAskUser {
            question: prompt.question,
            options: prompt.options,
            response_tx: prompt.response_tx,
        });
        app.set_turn_notice(
            crate::ActivityStatus::Info,
            "Waiting for answer",
            "AskUser is waiting for your reply",
            None,
        );
        app.input_clear();
        app.jump_to_bottom();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_disconnected_message_names_running_task() {
        assert_eq!(
            background_disconnected_message("Compacting...", "en"),
            "Background task stopped unexpectedly: Compacting..."
        );
        assert_eq!(
            background_disconnected_message("", "en"),
            "Background task stopped unexpectedly."
        );
    }

    #[test]
    fn consensus_display_uses_labels_without_raw_prompts() {
        let results = "[task-1] Correctness and edge cases (completed)\n\
            **Interpretation**\n\
            1. Inspect parser entry points.\n\
            2. Add regression tests.\n\n\
            [task-2] Smallest viable implementation (completed)\n\
            Keep the diff narrow.\n\
            Avoid new abstractions.";

        let message = consensus_display_message(
            &crate::ConsensusWorkflow::Plan("fix parser".to_string()),
            "Tasks: 2/2 completed, 0 failed, 0 in progress, 0 pending",
            results,
            2,
            0,
        );

        assert!(message.contains("Plan consensus collected"));
        assert!(message.contains("Analysis Result"));
        assert!(message.contains("Sub-agent Consensus"));
        assert!(message.contains("Decision Trace"));
        assert!(message.contains("\u{250C}\u{2500} 1/2 Correctness and edge cases"));
        assert!(message.contains("Inspect parser entry points."));
        assert!(message.contains("\u{250C}\u{2500} 2/2 Smallest viable implementation"));
        assert!(!message.contains("[task-1]"));
        assert!(!message.contains("You are a read-only planning sub-agent"));
    }

    #[test]
    fn synthesis_prompt_requires_visible_decision_trace() {
        let prompt = build_consensus_synthesis_prompt(
            &crate::ConsensusWorkflow::Debug("panic on empty input".to_string()),
            "[task-1] Root cause (completed)\nparser assumes first token",
        );

        assert!(prompt.contains("Analysis Result"));
        assert!(prompt.contains("Sub-agent Consensus"));
        assert!(prompt.contains("Decision Trace"));
        assert!(prompt.contains("agreement"));
        assert!(prompt.contains("disagreement"));
        assert!(prompt.contains("adopted evidence"));
        assert!(prompt.contains("rejected alternatives"));
        assert!(prompt.contains("verify with reads/runs"));
        assert!(prompt.contains("Sub-agent hypotheses"));
    }

    #[test]
    fn swarm_done_message_surfaces_subagent_result_cards() {
        let message = swarm_done_display_message(
            "en",
            "Tasks: 1/1 completed, 0 failed",
            "[agent-1] Completed: Inspect parser",
            "[task-1] Inspect parser (completed)\nFound parse boundary issue.",
            1,
            0,
        );

        assert!(message.contains("Analysis Result"));
        assert!(message.contains("Sub-agent Results"));
        assert!(message.contains("Inspect parser"));
        assert!(message.contains("Found parse boundary issue."));
        assert!(message.contains("Progress"));
    }

    #[test]
    fn consensus_cards_split_on_task_headers_not_blank_lines() {
        let results = "[task-1] Correctness and edge cases (completed)\n\
            First paragraph.\n\n\
            Second paragraph should stay inside the first card.\n\n\
            [task-2] Risk and rollback (completed)\n\
            Roll back by reverting the focused diff.";

        let cards = consensus_result_cards(results);

        assert_eq!(cards.len(), 2);
        assert!(cards[0].contains("First paragraph."));
        assert!(cards[0].contains("Second paragraph should stay inside the first card."));
        assert!(cards[1].contains("Risk and rollback"));
    }

    #[test]
    fn swarm_progress_formatter_preserves_existing_chat_text() {
        let event = code_cli_core::swarm::SwarmProgressEvent::started(
            "agent-1",
            "task-1",
            "Inspect parser",
        );

        assert_eq!(
            format_swarm_progress_event(&event),
            "[agent-1] Starting: Inspect parser"
        );
    }
}
