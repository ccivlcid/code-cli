use super::mcp::{
    pending_mcp_add, pending_mcp_edit, pending_mcp_list, pending_mcp_reload, pending_mcp_remove,
};
use super::session_actions::{pending_list_sessions, pending_load_session, pending_save_session};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use code_cli_provider::ContentBlock;

use crate::{ActivityStatus, App, BackgroundResult, ChatMessage, PendingAction, i18n};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

struct BackgroundSwarmTask {
    tasks: Vec<String>,
    provider: Arc<dyn code_cli_provider::LlmProvider>,
    model: String,
    cwd: std::path::PathBuf,
    tool_ctx: code_cli_tools::ToolContext,
    config: code_cli_core::swarm::SwarmConfig,
    cancel: Arc<AtomicBool>,
    permission_tx: code_cli_tools::PermissionTx,
    bg_tx: tokio::sync::mpsc::UnboundedSender<BackgroundResult>,
}

pub(crate) async fn handle_pending_actions(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    let action = app.pending_action.take()?;
    match action {
        PendingAction::SaveSession => pending_save_session(app).await,
        PendingAction::LoadSession(id) => pending_load_session(app, &id).await,
        PendingAction::ClearMessages => {
            app.engine.clear_messages().await;
            if let (Some(cron), Ok(ctx)) = (&app.cron, app.engine.tool_ctx.try_read()) {
                cron.update_tool_context(ctx.clone());
            }
        }
        PendingAction::Compact => pending_compact(app),
        PendingAction::Swarm { tasks, config } => pending_swarm(app, tasks, config),
        PendingAction::ListSessions => pending_list_sessions(app),
        PendingAction::AliasSubmit(expansion) => pending_alias_submit(app, event_rx, expansion),
        PendingAction::HiddenSubmit { prompt, display } => {
            pending_hidden_submit(app, event_rx, prompt, display);
        }
        PendingAction::SkillSubmit { name, body } => {
            pending_skill_submit(app, event_rx, name, body);
        }
        PendingAction::CronList => pending_cron_list(app).await,
        PendingAction::CronRemove(id) => pending_cron_remove(app, &id).await,
        PendingAction::McpList => pending_mcp_list(app).await,
        PendingAction::McpAdd { name, config } => pending_mcp_add(app, name, config),
        PendingAction::McpEdit { name, config } => pending_mcp_edit(app, name, config),
        PendingAction::McpRemove(name) => pending_mcp_remove(app, name),
        PendingAction::McpReload(name) => pending_mcp_reload(app, name),
        PendingAction::Reindex { handle, lang } => {
            pending_reindex(app, handle, &lang).await;
        }
        PendingAction::TalkInterject(text) => {
            pending_talk_interject(app, event_rx, text);
        }
    }
    None
}

fn pending_talk_interject(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    text: String,
) {
    let was_streaming = app.is_streaming;
    if was_streaming {
        // Re-use the streaming-mode cancel path: clears in-flight tools, the
        // permission channel, the assistant's partial response, and the event
        // receiver so the next submit starts on a clean slate.
        crate::event::cancel_streaming(app, event_rx);
    }
    app.queued_message = Some(text.clone());
    // Two frames out is the same delay turn_complete uses, so the event loop
    // picks the queue up on its next idle pass and submits like a normal user
    // turn — no need for a special submit code path here.
    app.queued_submit_frame = app.frame.wrapping_add(2);

    let preview = talk_preview(&text);
    let key = if was_streaming {
        "msg.talk.interrupted"
    } else {
        "msg.talk.scheduled"
    };
    app.push_system_msg(format!("{} \u{2014} {}", i18n::t(key, app.lang()), preview));
}

fn talk_preview(text: &str) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > 80 {
        let head: String = collapsed.chars().take(77).collect();
        format!("{head}...")
    } else {
        collapsed
    }
}

fn pending_compact(app: &mut App) {
    if reject_if_background_running(app) {
        return;
    }
    let messages_handle = app.engine.messages_handle();
    let provider = app.engine.provider.clone();
    let model = app.engine.model.clone();
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_label = i18n::t("msg.compacting", app.lang()).to_string();
    tokio::spawn(async move {
        let snapshot = messages_handle.lock().await.clone();
        let result =
            code_cli_core::compaction::compact_messages(&snapshot, &provider, &model, 4).await;
        match result {
            Ok(compacted) => {
                let mut current = messages_handle.lock().await;
                let before = code_cli_core::compaction::estimate_tokens(&current);
                match code_cli_core::compaction::merge_compaction_result(
                    &snapshot, compacted, &current,
                ) {
                    Some(merged) => {
                        let after = code_cli_core::compaction::estimate_tokens(&merged);
                        *current = merged;
                        let _ = bg_tx.send(BackgroundResult::Compacted(Ok((before, after))));
                    }
                    None => {
                        let _ = bg_tx.send(BackgroundResult::CompactionSkipped);
                    }
                }
            }
            Err(e) => {
                let _ = bg_tx.send(BackgroundResult::Compacted(Err(e)));
            }
        }
    });
}

fn pending_swarm(app: &mut App, tasks: Vec<String>, config: code_cli_core::swarm::SwarmConfig) {
    if reject_if_background_running(app) {
        return;
    }
    let provider = app.engine.provider.clone();
    let model = app.engine.model.clone();
    let cwd = std::path::PathBuf::from(&app.cwd);
    let Ok(tool_ctx) = app.engine.tool_ctx.try_read().map(|ctx| ctx.clone()) else {
        app.push_system_msg("Could not read tool context (lock contention).".to_string());
        return;
    };
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    let (perm_tx, perm_rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_cancel = Some(cancel.clone());
    app.perm_rx = Some(perm_rx);
    app.bg_tasks.general_label = match &app.consensus_workflow {
        Some(crate::ConsensusWorkflow::Plan(_)) => "Plan consensus running...".to_string(),
        Some(crate::ConsensusWorkflow::Debug(_)) => "Debug consensus running...".to_string(),
        None => i18n::t("msg.swarm_running", app.lang()).to_string(),
    };
    if app.consensus_workflow.is_none() {
        app.start_swarm_status(tasks.len());
    }
    tokio::spawn(run_swarm_task(BackgroundSwarmTask {
        tasks,
        provider,
        model,
        cwd,
        tool_ctx,
        config,
        cancel,
        permission_tx: perm_tx,
        bg_tx,
    }));
}

async fn run_swarm_task(task: BackgroundSwarmTask) {
    let (progress_tx, mut progress_rx) =
        tokio::sync::mpsc::unbounded_channel::<code_cli_core::swarm::SwarmProgressEvent>();
    let bg_tx_fwd = task.bg_tx.clone();
    let forwarder = tokio::spawn(async move {
        while let Some(event) = progress_rx.recv().await {
            let _ = bg_tx_fwd.send(BackgroundResult::SwarmProgress(event));
        }
    });
    let runtime = code_cli_core::swarm::SwarmRuntime {
        cancel: task.cancel,
        permission_tx: Some(task.permission_tx),
        progress_tx,
    };
    match code_cli_core::swarm::run_swarm(
        task.tasks,
        task.provider,
        &task.model,
        &task.cwd,
        task.config,
        task.tool_ctx,
        runtime,
    )
    .await
    {
        Ok(task_list) => {
            let _ = forwarder.await;
            let _ = task.bg_tx.send(BackgroundResult::SwarmDone {
                summary: task_list.summary(),
                log: String::new(),
                results: task_list.all_results(),
                completed_count: task_list.completed_count(),
                failed_count: task_list.failed_count(),
            });
        }
        Err(e) => {
            let _ = task
                .bg_tx
                .send(BackgroundResult::SwarmFailed(e.to_string()));
        }
    }
}

pub(crate) fn reject_if_background_running(app: &mut App) -> bool {
    if app.bg_tasks.general_rx.is_none() {
        return false;
    }
    let message = background_busy_message(&app.bg_tasks.general_label, app.lang());
    app.push_system_msg(message);
    true
}

fn background_busy_message(label: &str, lang: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        i18n::t("msg.background_busy", lang).to_string()
    } else {
        let prefix = i18n::t("msg.background_busy", lang).trim_end_matches('.');
        format!("{}: {}", prefix, label)
    }
}

fn pending_alias_submit(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    expansion: String,
) {
    pending_prompt_submit(app, event_rx, expansion, None, None);
}

fn pending_hidden_submit(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    prompt: String,
    display: String,
) {
    pending_prompt_submit(app, event_rx, prompt, None, Some(display));
}

fn pending_skill_submit(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    skill_name: String,
    body: String,
) {
    pending_prompt_submit(app, event_rx, body, Some(skill_name), None);
}

fn pending_prompt_submit(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    expansion: String,
    extra_skill: Option<String>,
    display_override: Option<String>,
) {
    if !can_start_alias_submit(
        app.is_streaming,
        event_rx.is_some(),
        app.pending_permission.is_some(),
    ) {
        app.push_system_msg(i18n::t("msg.response_in_progress", app.lang()).to_string());
        return;
    }
    let cwd = std::path::PathBuf::from(&app.cwd);
    let submitted = crate::decision::resolve_pending_decision_input(app, &expansion);
    let expanded = crate::mention_expand::expand_mentions(&submitted, &cwd);
    let display_text = display_override.as_deref().unwrap_or(&expansion);
    push_user_message_with_images(app, display_text, &expanded);
    begin_streaming_turn(app, &submitted, extra_skill.as_deref());
    let content = build_content_blocks(&expanded);
    let (erx, prx, arx) = app.engine.submit_with_content_interactive(content);
    *event_rx = Some(erx);
    app.perm_rx = Some(prx);
    app.ask_user_rx = Some(arx);
}

fn push_user_message_with_images(
    app: &mut App,
    expansion: &str,
    expanded: &crate::mention_expand::ExpandedSubmission,
) {
    let mut display_text = expansion.to_string();
    if !expanded.images.is_empty() {
        display_text.push_str(&crate::mention_expand::format_image_indicator(
            &expanded.images,
        ));
    }
    app.messages.push(ChatMessage {
        role: "user".to_string(),
        content: display_text,
    });
}

fn begin_streaming_turn(app: &mut App, expansion: &str, extra_skill: Option<&str>) {
    app.workspace.begin_turn();
    app.clear_interview_question();
    app.is_streaming = true;
    app.stream_usage = None;
    app.turn_start = Some(std::time::Instant::now());
    app.set_turn_notice(
        ActivityStatus::Running,
        "Analyzing request",
        "Waiting for the model to choose the next step",
        None,
    );
    app.auto_scroll = true;
    app.scroll = 0;
    app.sync_skills_with_query_and_extra(expansion, extra_skill);
}

fn build_content_blocks(expanded: &crate::mention_expand::ExpandedSubmission) -> Vec<ContentBlock> {
    let mut content = Vec::with_capacity(expanded.images.len() + 1);
    for image in &expanded.images {
        content.push(ContentBlock::image_base64(
            image.media_type.clone(),
            image.base64_data.clone(),
        ));
    }
    content.push(ContentBlock::Text {
        text: expanded.text.clone(),
    });
    content
}

fn can_start_alias_submit(
    is_streaming: bool,
    has_event_rx: bool,
    has_pending_permission: bool,
) -> bool {
    !is_streaming && !has_event_rx && !has_pending_permission
}

async fn pending_cron_list(app: &mut App) {
    if let Some(cron) = &app.cron {
        let tasks = cron.list().await;
        if tasks.is_empty() {
            app.push_system_msg(i18n::t("msg.no_scheduled_tasks", app.lang()).to_string());
        } else {
            let lines: Vec<String> = tasks
                .iter()
                .map(|t| {
                    let interval = if t.interval_secs == 0 {
                        i18n::t("msg.once", app.lang()).to_string()
                    } else {
                        format!("{} {}s", i18n::t("msg.every", app.lang()), t.interval_secs)
                    };
                    let status = if t.active {
                        i18n::t("msg.active", app.lang())
                    } else {
                        i18n::t("msg.done", app.lang())
                    };
                    format!(
                        "  {} \u{2014} {} ({}, {}: {}, {})",
                        t.id,
                        t.name,
                        interval,
                        i18n::t("msg.runs", app.lang()),
                        t.run_count,
                        status
                    )
                })
                .collect();
            app.push_system_msg(format!(
                "{} ({}):\n{}",
                i18n::t("msg.scheduled_tasks", app.lang()),
                tasks.len(),
                lines.join("\n")
            ));
        }
    } else {
        app.push_system_msg(i18n::t("msg.no_scheduler_active", app.lang()).to_string());
    }
}

async fn pending_reindex(
    app: &mut App,
    handle: std::sync::Arc<code_cli_index::GraphHandle>,
    lang: &str,
) {
    let start = std::time::Instant::now();
    match handle.force_rebuild().await {
        Ok(count) => {
            let ms = start.elapsed().as_millis();
            // Templated so the localized strings can reorder `{count}`/`{ms}`
            // (Korean swaps the noun/number order vs English).
            let body = i18n::t("msg.reindex_done", lang)
                .replace("{count}", &count.to_string())
                .replace("{ms}", &ms.to_string());
            app.push_system_msg(format!("\u{2713} {}", body));
        }
        Err(e) => {
            app.push_system_msg(format!("{}: {}", i18n::t("msg.reindex_failed", lang), e));
        }
    }
}

async fn pending_cron_remove(app: &mut App, id: &str) {
    if let Some(cron) = &app.cron {
        if cron.remove(id).await {
            app.push_system_msg(format!(
                "\u{2713} {}: {}",
                i18n::t("msg.removed_task", app.lang()),
                id
            ));
        } else {
            app.push_system_msg(format!(
                "{}: {}",
                i18n::t("msg.task_not_found", app.lang()),
                id
            ));
        }
    } else {
        app.push_system_msg(i18n::t("msg.no_scheduler_active", app.lang()).to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_busy_message_uses_label_when_available() {
        assert_eq!(
            background_busy_message("Swarm running...", "en"),
            "A background task is already running: Swarm running..."
        );
    }

    #[test]
    fn background_busy_message_handles_empty_label() {
        assert_eq!(
            background_busy_message("", "en"),
            "A background task is already running."
        );
    }

    #[test]
    fn alias_submit_waits_for_in_flight_turn_to_finish() {
        assert!(!can_start_alias_submit(true, false, false));
        assert!(!can_start_alias_submit(false, true, false));
        assert!(!can_start_alias_submit(false, false, true));
        assert!(can_start_alias_submit(false, false, false));
    }
}
