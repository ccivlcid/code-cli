//! User-input submission and turn launching. The two `submit*` entry points
//! spawn the turn loop on tokio and stream `TurnEvent`s + permission prompts
//! back to the caller.

use std::sync::atomic::Ordering;

use code_cli_provider::{ApiMessage, ContentBlock, Role};
use code_cli_tools::{PermissionAnswer, PermissionMode, PermissionPayload, PermissionPrompt};

use super::Engine;
use super::helpers::{join_text_blocks, remove_cancelled_user_only_turn};
use crate::project_config::OnVerifyFailure;
use crate::query::{MANAGED_CLI_EDITS_PERMISSION, ResponseMetrics, TurnEvent, run_turn_loop};
use crate::verify::{format_failure_feedback, run_verify_command};

impl Engine {
    /// Convenience wrapper around [`Self::submit_with_content`] for plain text
    /// prompts.
    pub fn submit(
        &self,
        user_input: &str,
    ) -> (
        tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>,
    ) {
        self.submit_with_content(vec![ContentBlock::Text {
            text: user_input.to_string(),
        }])
    }

    /// Submit a user turn with pre-built content blocks. Lets callers attach
    /// images (or other non-text content) alongside the prompt without
    /// reflowing the whole submit pipeline. The text content of all blocks is
    /// joined for keyword/skill context derivation.
    pub fn submit_with_content(
        &self,
        content: Vec<ContentBlock>,
    ) -> (
        tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>,
    ) {
        let (rx, perm_rx, _) = self.submit_with_content_inner(content, None, false);
        (rx, perm_rx)
    }

    /// Submit a user turn with both permission prompts and AskUser prompts
    /// wired back to an interactive caller such as the TUI.
    pub fn submit_with_content_interactive(
        &self,
        content: Vec<ContentBlock>,
    ) -> (
        tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::AskUserPrompt>,
    ) {
        self.submit_with_content_inner(content, None, true)
    }

    /// Submit a user turn while persisting a smaller history representation.
    ///
    /// Some orchestration flows need to send a large, role-specific prompt to
    /// the provider for the current turn, but keeping that internal prompt in
    /// the long-lived conversation makes later turns slow and noisy. This
    /// method lets the current provider call see `content` while the session
    /// history retains `history_content` after the turn completes.
    pub fn submit_with_content_and_history(
        &self,
        content: Vec<ContentBlock>,
        history_content: Vec<ContentBlock>,
    ) -> (
        tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>,
    ) {
        let (rx, perm_rx, _) =
            self.submit_with_content_inner(content, Some(history_content), false);
        (rx, perm_rx)
    }

    fn submit_with_content_inner(
        &self,
        content: Vec<ContentBlock>,
        history_content: Option<Vec<ContentBlock>>,
        interactive_ask_user: bool,
    ) -> (
        tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>,
        tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::AskUserPrompt>,
    ) {
        // Reset cancel flag at the start of every new turn.
        self.cancel.store(false, Ordering::Relaxed);

        let messages = self.messages.clone();
        let turn_lock = self.turn_lock.clone();
        let provider = self.provider.clone();
        let registry = self.registry.clone();
        let tool_ctx_handle = self.tool_ctx.clone();
        let model = self.model.clone();
        // Per-turn context derives from joined text content; image blocks
        // contribute no keywords.
        let user_text = join_text_blocks(&content);
        let system_prompt = self.build_prompt_with_context(&user_text);
        let cancel = self.cancel.clone();
        let hooks = self.hooks.clone();
        let verify_cfg = self.project_config.verify.clone();
        let user_msg = ApiMessage {
            role: Role::User,
            content,
        };

        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let (perm_tx, perm_rx) = tokio::sync::mpsc::unbounded_channel();
        let (ask_user_tx, ask_user_rx) = tokio::sync::mpsc::unbounded_channel();
        let ask_user_tx = interactive_ask_user.then_some(ask_user_tx);

        tokio::spawn(async move {
            let _turn_guard = turn_lock.lock().await;

            // Append the user message to the shared history and snapshot
            // under a single lock acquisition.
            let (base_len, mut turn_messages) = {
                let mut guard = messages.lock().await;
                let base_len = guard.len();
                guard.push(user_msg);
                (base_len, guard.clone())
            };

            // Snapshot the tool context for this turn. The turn loop mutates a
            // local copy via tool calls and we publish a `ToolContextUpdated`
            // event whenever it changes; the consumer (TUI/WS) writes the new
            // value back to the shared lock.
            let mut tool_ctx = tool_ctx_handle.read().await.clone();
            // Stamp a fresh turn id so file-mutating tools can group their
            // `edit_journal` entries by user submission.
            tool_ctx.turn_id = Some(uuid::Uuid::new_v4().to_string());

            if !preflight_managed_cli_permission(
                &provider,
                &mut tool_ctx,
                &tool_ctx_handle,
                &perm_tx,
                &tx,
                &model,
            )
            .await
            {
                return;
            }

            let cwd = tool_ctx.cwd.clone();
            // Snapshot the journal entry count before the turn so the
            // verify gate can detect "did this turn touch any files?"
            // without rescanning every entry.
            let journal_before = code_cli_tools::edit_journal::read_all(&cwd).len();
            let worktree_before = crate::git::detect_worktree_snapshot(&cwd).await;

            let result = run_turn_loop(crate::query::TurnParams {
                messages: &mut turn_messages,
                system_prompt: &system_prompt,
                provider: provider.clone(),
                registry: registry.clone(),
                tool_ctx: &tool_ctx,
                model: &model,
                event_tx: tx.clone(),
                cancel: cancel.clone(),
                hooks: hooks.clone(),
                permission_tx: Some(perm_tx.clone()),
                ask_user_tx: ask_user_tx.clone(),
            })
            .await;

            if let Err(e) = result {
                tracing::error!("Turn loop error: {}", e);
            }

            if cancel.load(Ordering::Relaxed) {
                remove_cancelled_user_only_turn(&mut turn_messages, base_len);
            }

            let changed_paths = if cancel.load(Ordering::Relaxed) {
                Vec::new()
            } else {
                let worktree_after = crate::git::detect_worktree_snapshot(&cwd).await;
                worktree_before.changed_paths_since(&worktree_after)
            };

            if !changed_paths.is_empty() {
                let _ = tx.send(TurnEvent::WorktreeChanged {
                    paths: changed_paths.clone(),
                });
            }

            // Self-verification: only runs when the turn was not cancelled,
            // verify is enabled in `auto` mode, and at least one file
            // change was recorded in this submission. The follow-up turns
            // (when feedback mode injects failure output) are also gated
            // by the same `auto` flag and the iteration cap.
            if !cancel.load(Ordering::Relaxed) && verify_cfg.auto && verify_cfg.is_enabled() {
                run_verification_loop(VerificationLoopParams {
                    cwd: &cwd,
                    journal_before,
                    changed_paths,
                    verify_cfg: &verify_cfg,
                    turn_messages: &mut turn_messages,
                    system_prompt: &system_prompt,
                    provider: &provider,
                    registry: &registry,
                    tool_ctx: &tool_ctx,
                    model: &model,
                    event_tx: &tx,
                    cancel: cancel.clone(),
                    hooks: &hooks,
                    permission_tx: Some(&perm_tx),
                    ask_user_tx: ask_user_tx.as_ref(),
                })
                .await;
            }

            // Publish messages added by the turn loop (assistant response and
            // tool results) back to the shared history.
            if !cancel.load(Ordering::Relaxed)
                && let Some(history_content) = history_content
            {
                replace_submitted_user_history(&mut turn_messages, base_len, history_content);
            }
            *messages.lock().await = turn_messages;
        });

        (rx, perm_rx, ask_user_rx)
    }

    /// Cancel the in-flight turn (if any). Safe to call when no turn is
    /// running — sets a flag the turn loop polls between provider calls.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn replace_submitted_user_history(
    turn_messages: &mut [ApiMessage],
    submitted_idx: usize,
    history_content: Vec<ContentBlock>,
) {
    let Some(message) = turn_messages.get_mut(submitted_idx) else {
        return;
    };
    if message.role == Role::User {
        message.content = history_content;
    }
}

async fn preflight_managed_cli_permission(
    provider: &std::sync::Arc<dyn code_cli_provider::LlmProvider>,
    tool_ctx: &mut code_cli_tools::ToolContext,
    shared_tool_ctx: &tokio::sync::RwLock<code_cli_tools::ToolContext>,
    permission_tx: &tokio::sync::mpsc::UnboundedSender<PermissionPrompt>,
    event_tx: &tokio::sync::mpsc::UnboundedSender<TurnEvent>,
    model: &str,
) -> bool {
    if !provider.is_managed_agent() {
        return true;
    }
    match tool_ctx.permission_mode {
        PermissionMode::Bypass | PermissionMode::AcceptEdits => {
            tool_ctx.permission_mode = PermissionMode::Bypass;
            true
        }
        PermissionMode::Plan | PermissionMode::Default => {
            preflight_default_managed_cli_permission(
                provider,
                tool_ctx,
                shared_tool_ctx,
                permission_tx,
                event_tx,
                model,
            )
            .await
        }
    }
}

async fn preflight_default_managed_cli_permission(
    provider: &std::sync::Arc<dyn code_cli_provider::LlmProvider>,
    tool_ctx: &mut code_cli_tools::ToolContext,
    shared_tool_ctx: &tokio::sync::RwLock<code_cli_tools::ToolContext>,
    permission_tx: &tokio::sync::mpsc::UnboundedSender<PermissionPrompt>,
    event_tx: &tokio::sync::mpsc::UnboundedSender<TurnEvent>,
    model: &str,
) -> bool {
    if tool_ctx
        .session_allowed
        .iter()
        .any(|tool| tool == MANAGED_CLI_EDITS_PERMISSION)
    {
        tool_ctx.permission_mode = PermissionMode::Bypass;
        return true;
    }

    match ask_managed_cli_edit_permission(provider, tool_ctx, permission_tx).await {
        PermissionAnswer::Allow => {
            tool_ctx.permission_mode = PermissionMode::Bypass;
            true
        }
        PermissionAnswer::AlwaysAllow => {
            tool_ctx.permission_mode = PermissionMode::Bypass;
            if !tool_ctx
                .session_allowed
                .iter()
                .any(|tool| tool == MANAGED_CLI_EDITS_PERMISSION)
            {
                tool_ctx
                    .session_allowed
                    .push(MANAGED_CLI_EDITS_PERMISSION.to_string());
            }
            {
                let mut shared = shared_tool_ctx.write().await;
                shared.session_allowed = tool_ctx.session_allowed.clone();
            }
            let _ = event_tx.send(TurnEvent::ToolContextUpdated(tool_ctx.clone()));
            true
        }
        PermissionAnswer::Deny => {
            let usage = code_cli_provider::TokenUsage::default();
            let _ = event_tx.send(TurnEvent::Error(
                "Managed CLI provider was not started because permission was denied.".to_string(),
            ));
            let _ = event_tx.send(TurnEvent::TurnComplete {
                usage,
                metrics: ResponseMetrics::from_parts(
                    provider.name(),
                    model,
                    std::time::Duration::ZERO,
                    None,
                    0,
                ),
            });
            false
        }
    }
}

async fn ask_managed_cli_edit_permission(
    provider: &std::sync::Arc<dyn code_cli_provider::LlmProvider>,
    tool_ctx: &code_cli_tools::ToolContext,
    permission_tx: &tokio::sync::mpsc::UnboundedSender<PermissionPrompt>,
) -> PermissionAnswer {
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    let prompt = PermissionPrompt {
        tool_name: MANAGED_CLI_EDITS_PERMISSION.to_string(),
        description: "Allow WRAP mode external CLI to run this turn?".to_string(),
        input_summary: format!(
            "Provider: {}\nRuntime: WRAP mode\nWorking directory: {}\n\nExternal CLI owns its internal tools. code-cli preflights this turn and shows parsed telemetry; native per-tool permissions, hooks, and MCP do not wrap internal CLI actions.\n\nChild CLI prompts are disabled so code-cli remains the outer approval gate.",
            provider.name(),
            tool_ctx.cwd.display()
        ),
        payload: PermissionPayload::None,
        response_tx,
    };
    if permission_tx.send(prompt).is_err() {
        return PermissionAnswer::Deny;
    }
    response_rx.await.unwrap_or(PermissionAnswer::Deny)
}

struct VerificationLoopParams<'a> {
    cwd: &'a std::path::Path,
    journal_before: usize,
    changed_paths: Vec<String>,
    verify_cfg: &'a crate::project_config::VerifyConfig,
    turn_messages: &'a mut Vec<ApiMessage>,
    system_prompt: &'a str,
    provider: &'a std::sync::Arc<dyn code_cli_provider::LlmProvider>,
    registry: &'a std::sync::Arc<code_cli_tools::ToolRegistry>,
    tool_ctx: &'a code_cli_tools::ToolContext,
    model: &'a str,
    event_tx: &'a tokio::sync::mpsc::UnboundedSender<TurnEvent>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    hooks: &'a std::sync::Arc<crate::hooks::HookManager>,
    permission_tx: Option<&'a tokio::sync::mpsc::UnboundedSender<code_cli_tools::PermissionPrompt>>,
    ask_user_tx: Option<&'a tokio::sync::mpsc::UnboundedSender<code_cli_tools::AskUserPrompt>>,
}

/// After the turn loop ends, optionally run the configured verify command
/// and — under `feedback` mode — re-enter the turn loop with the failure
/// output injected as a follow-up user message.
///
/// Stops as soon as one of:
/// - the verify command passes (success path),
/// - `max_iterations` is hit (gives up gracefully so the model cannot
///   spin forever),
/// - the user cancels (cancel flag is polled both inside `run_verify_command`
///   and around the turn-loop call), or
/// - `on_failure_mode()` returns `Ask`/`Off` (single-shot, no retry).
async fn run_verification_loop(params: VerificationLoopParams<'_>) {
    let VerificationLoopParams {
        cwd,
        journal_before,
        changed_paths,
        verify_cfg,
        turn_messages,
        system_prompt,
        provider,
        registry,
        tool_ctx,
        model,
        event_tx,
        cancel,
        hooks,
        permission_tx,
        ask_user_tx,
    } = params;

    let journal_after = code_cli_tools::edit_journal::read_all(cwd).len();
    if journal_after <= journal_before && changed_paths.is_empty() {
        // No file mutations recorded in this turn — nothing to verify.
        return;
    }

    let mode = verify_cfg.on_failure_mode();
    let max_iterations = verify_cfg.max_iterations.max(1);

    for iteration in 1..=max_iterations {
        if cancel.load(Ordering::Relaxed) {
            return;
        }

        let outcome = run_verify_command(&verify_cfg.command, cancel.clone()).await;
        let _ = event_tx.send(TurnEvent::VerifyOutcome {
            command: verify_cfg.command.clone(),
            iteration,
            max_iterations,
            outcome: outcome.clone(),
        });

        // Always surface the verify summary so the user sees that it ran,
        // even on success. Body is intentionally short — full failure
        // detail goes into the follow-up user message under `feedback`.
        let _ = event_tx.send(TurnEvent::TextDelta(format!(
            "\n[verify {}/{}] {}\n",
            iteration,
            max_iterations,
            outcome.summary()
        )));

        if outcome.success {
            return;
        }

        if cancel.load(Ordering::Relaxed) || outcome.cancelled {
            return;
        }

        // Feedback mode: inject failure as a user message and re-run the
        // turn loop. `Ask` and `Off` exit immediately (the user message in
        // the surface event is enough — we do not loop the model on its
        // own failure under those modes).
        if mode != OnVerifyFailure::Feedback {
            return;
        }

        if iteration == max_iterations {
            let _ = event_tx.send(TurnEvent::TextDelta(format!(
                "\n[verify] giving up after {} iteration(s); fix manually.\n",
                max_iterations
            )));
            return;
        }

        let feedback = format_failure_feedback(&verify_cfg.command, &outcome);
        turn_messages.push(ApiMessage {
            role: Role::User,
            content: vec![ContentBlock::Text { text: feedback }],
        });

        // Snapshot journal again so the next iteration's "did anything
        // change?" check considers only this iteration's edits.
        let journal_pre_retry = code_cli_tools::edit_journal::read_all(cwd).len();

        let result = run_turn_loop(crate::query::TurnParams {
            messages: turn_messages,
            system_prompt,
            provider: provider.clone(),
            registry: registry.clone(),
            tool_ctx,
            model,
            event_tx: event_tx.clone(),
            cancel: cancel.clone(),
            hooks: hooks.clone(),
            permission_tx: permission_tx.cloned(),
            ask_user_tx: ask_user_tx.cloned(),
        })
        .await;
        if let Err(e) = result {
            tracing::error!("Verify-feedback turn loop error: {}", e);
            return;
        }
        // If the model declined to make any edits, re-running verify will
        // produce the same failure — bail to avoid a deterministic loop.
        let journal_post_retry = code_cli_tools::edit_journal::read_all(cwd).len();
        if journal_post_retry == journal_pre_retry {
            let _ = event_tx.send(TurnEvent::TextDelta(
                "\n[verify] model made no edits — stopping retry loop.\n".to_string(),
            ));
            return;
        }
    }
}
