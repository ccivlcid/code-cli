use anyhow::Result;
use crossterm::{
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};
use ratatui::{Terminal, backend::CrosstermBackend, style::Color};
use std::sync::Arc;
mod actions;
mod app;
mod command_palette;
mod commands;
mod decision;
mod event;
mod i18n;
mod markdown;
mod mcp_config;
mod mcp_ui;
mod mention;
mod mention_expand;
mod profile;
mod render;
mod session_preview;
mod stream;
mod tools_display;
mod usage_windows;
mod workspace;

use code_cli_core::{AppConfig, Engine};
use code_cli_provider::LlmProvider;
use code_cli_tools::ToolRegistry;

// Re-exports for internal use across modules
pub(crate) use app::{
    App, BackgroundResult, BgTasks, ChangeRecord, ChangesViewer, ChangesViewerMode, ChatMessage,
    ConsensusKind, ConsensusStage, ConsensusWorkflow, ConversationMatch, ConversationSearch,
    FileViewer, HistorySearch, InterviewPrompt, MessageChangeTarget, MessageToolTarget, Overlays,
    PastedChunk, PendingAskUser, PendingPermission, Picker, PickerAction, PickerItem,
    PlanPipelineRuntime, PlanPipelineStage, RalphLoopState, RenderCache, StreamingCache,
    TextSelection, ToolOutputRecord, tool_output_record,
};
pub(crate) use command_palette::command_palette_items;
pub(crate) use commands::{
    PendingAction, SlashCommandItem, apply_approval_policy, apply_pet_selection,
    apply_plan_pipeline_selection, apply_provider_change, command_requires_input,
    cycle_approval_policy, handle_slash_command, maybe_continue_plan_pipeline,
    open_command_palette, open_plan_pipeline_setup, restore_plan_pipeline_runtime,
    try_start_plan_pipeline, update_menu,
};
pub(crate) use event::run_app;
pub(crate) use mention::{apply_mention_selection, open_mention_picker, refresh_mention_picker};
pub(crate) use render::{
    StreamRenderState, detail_line_count, ensure_streaming_stable_heights, layout_areas,
    rendered_line_height, rendered_lines_height, ui, update_msg_cache,
};
pub(crate) use tools_display::{format_elapsed, render_assistant_content};
pub(crate) use usage_windows::{UsageWindowTotals, load_usage_windows, record_turn_usage};
pub(crate) use workspace::{
    ActivityStatus, CheckActivity, FileActivity, GraphActivity, SidePanelTab, Toast, TurnSummary,
    WorkspaceState,
};

// ── Theme ──────────────────────────────────────────────────

// ── Theme System ──────────────────────────────────────────
// Color tokens (dark theme)

#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub user_bg: Color,
    pub assistant: Color,
    pub system: Color,
    pub tool: Color,
    pub error: Color,
    pub success: Color,
    pub dim: Color,
    pub border: Color,
    pub prompt: Color,
    pub accent: Color,
    /// Primary body text color. Replaces hardcoded `Color::White` so light
    /// theme stays readable on a light terminal.
    pub text: Color,
}

pub(crate) const DARK_THEME: Theme = Theme {
    user_bg: Color::Rgb(55, 55, 55),
    assistant: Color::Rgb(215, 119, 87),
    system: Color::Rgb(255, 193, 7),
    tool: Color::Rgb(215, 119, 87),
    error: Color::Rgb(255, 107, 128),
    success: Color::Rgb(78, 186, 101),
    dim: Color::Rgb(153, 153, 153),
    border: Color::Rgb(136, 136, 136),
    prompt: Color::Rgb(215, 119, 87),
    accent: Color::Rgb(255, 193, 7),
    text: Color::Rgb(255, 255, 255),
};

// Light theme color tokens
pub(crate) const LIGHT_THEME: Theme = Theme {
    user_bg: Color::Rgb(235, 235, 235),
    assistant: Color::Rgb(215, 119, 87), // brand orange — same on both themes
    system: Color::Rgb(200, 150, 0),
    tool: Color::Rgb(215, 119, 87),
    error: Color::Rgb(171, 43, 63),   // original lightTheme.error
    success: Color::Rgb(44, 122, 57), // original lightTheme.success
    dim: Color::Rgb(128, 128, 128),
    border: Color::Rgb(204, 204, 204),
    prompt: Color::Rgb(215, 119, 87),
    accent: Color::Rgb(200, 150, 0),
    text: Color::Rgb(20, 20, 20),
};

// ── Runtime Theme ─────────────────────────────────────────
// Global theme switch — AtomicBool controls dark/light at runtime.
// Functions without &App access use clr() to get the active theme.
use std::sync::atomic::{AtomicBool, Ordering};

static IS_DARK_THEME: AtomicBool = AtomicBool::new(true);

/// Get the currently active theme.
pub(crate) fn clr() -> &'static Theme {
    if IS_DARK_THEME.load(Ordering::Relaxed) {
        &DARK_THEME
    } else {
        &LIGHT_THEME
    }
}

/// Set the active theme. Called by /theme command.
pub(crate) fn set_theme_dark(dark: bool) {
    IS_DARK_THEME.store(dark, Ordering::Relaxed);
}

pub(crate) fn welcome_content(
    provider_name: &str,
    model_display: &str,
    cwd_display: &str,
    lang: &str,
) -> String {
    // WARNING: welcome format must match render.rs "welcome" role parser.
    format!(
        " ██████╗ ██████╗ ██████╗ ███████╗       ██████╗██╗     ██╗\n\
         ██╔════╝██╔═══██╗██╔══██╗██╔════╝      ██╔════╝██║     ██║\n\
         ██║     ██║   ██║██║  ██║█████╗  █████╗██║     ██║     ██║\n\
         ██║     ██║   ██║██║  ██║██╔══╝  ╚════╝██║     ██║     ██║\n\
         ╚██████╗╚██████╔╝██████╔╝███████╗      ╚██████╗███████╗██║\n\
         ╚═════╝ ╚═════╝ ╚═════╝ ╚══════╝       ╚═════╝╚══════╝╚═╝\n\
         :: code-cli — open-source Rust coding agent (MIT License) ::\n\n\
         {}: {} \u{2502} {}: {} \u{2502} v{}\n\
         {}: {}\n\n\
         {}\n\
         {}",
        i18n::t("welcome.provider", lang),
        provider_name,
        i18n::t("welcome.model", lang),
        model_display,
        env!("CARGO_PKG_VERSION"),
        i18n::t("welcome.directory", lang),
        cwd_display,
        i18n::t("welcome.type_message", lang),
        i18n::t("welcome.type_slash", lang),
    )
}

pub(crate) fn refresh_welcome_message(app: &mut App) {
    let model_display = {
        if app.engine.model.is_empty() {
            "default".to_string()
        } else {
            app.engine.model.clone()
        }
    };
    let lang = app.lang().to_string();
    let content = welcome_content(&app.provider_name, &model_display, &app.cwd, &lang);
    if let Some(message) = app.messages.iter_mut().find(|m| m.role == "welcome") {
        message.content = content;
        app.render_cache.lines.clear();
    }
}

// ── Symbols (platform-aware, matching original figures.ts) ─
#[cfg(target_os = "macos")]
pub(crate) const SYM_BULLET: &str = "\u{23FA}"; // ⏺ on macOS
#[cfg(not(target_os = "macos"))]
pub(crate) const SYM_BULLET: &str = "\u{25CF}"; // ● on other platforms

// ── Public Entry ───────────────────────────────────────────

pub async fn run(
    provider: Arc<dyn LlmProvider>,
    registry: Arc<ToolRegistry>,
    config: AppConfig,
    agent_runtime: code_cli_core::agent_tool::AgentRuntime,
    mcp_runtime: Arc<code_cli_tools::mcp_runtime::McpRuntime>,
    auto_approve: bool,
) -> Result<()> {
    // Windows: set console code page to UTF-8 for proper Korean/CJK rendering
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn SetConsoleOutputCP(code_page: u32) -> i32;
            fn SetConsoleCP(code_page: u32) -> i32;
        }
        unsafe {
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);
        }
    }

    // GC clipboard images older than 24h so the temp dir does not grow
    // unbounded across long-running sessions or repeated /paste use.
    crate::event::clipboard_image::cleanup_old_images(60 * 60 * 24);

    // Set up panic hook to restore terminal on crash
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Best-effort terminal restore
        let _ = disable_raw_mode();
        let _ = execute!(
            std::io::stdout(),
            DisableMouseCapture,
            DisableBracketedPaste,
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        default_panic(info);
    }));

    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    // Switch to the alternate screen buffer so ratatui's per-frame
    // diff-render redraws in place. Without alt screen, every Frame
    // is rendered into the terminal's normal scrollback buffer; when
    // a long-running session streams (input box height shifting,
    // streaming-tail rebuilding each tick), each rendered frame
    // accumulates as scrollback rather than overwriting in place,
    // surfacing as duplicate `Message queued` headers, multiple pet
    // faces, and stacked "Waiting for first response..." details.
    // `LeaveAlternateScreen` is paired in both the panic hook and the
    // normal-exit cleanup below so the user's terminal state is
    // restored on every exit path.
    execute!(
        stdout,
        EnterAlternateScreen,
        Clear(ClearType::All),
        crossterm::cursor::MoveTo(0, 0),
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let cwd = std::env::current_dir()?;
    let provider_name = provider.name().to_string();
    let engine =
        Engine::new_with_agent_runtime(provider, registry, &config, cwd.clone(), agent_runtime);
    if auto_approve {
        // `--auto-approve` overrides project config and runtime defaults:
        // user has explicitly opted out of the diff-approval gate.
        engine.force_approval_mode(code_cli_tools::permissions::ApprovalMode::Off);
    } else {
        // TUI default: Cursor-style "show diff before applying" for edits.
        // Project config wins (set_approval_mode_default only raises from Off).
        engine.set_approval_mode_default(code_cli_tools::permissions::ApprovalMode::EditsOnly);
    }

    let provider_mode = config.default_provider_entry().mode.clone();

    let cwd_display = cwd.display().to_string();
    let usage_model = config.default_provider_entry().model.clone();
    let usage_windows = load_usage_windows(&provider_name, &provider_mode, &usage_model);

    let lang = config.tui.language.clone();
    let dark_theme = !config.tui.theme.eq_ignore_ascii_case("light");
    set_theme_dark(dark_theme);
    let model_display = {
        let m = &config.default_provider_entry().model;
        if m.is_empty() { "default" } else { m.as_str() }.to_string()
    };
    let welcome = welcome_content(&provider_name, &model_display, &cwd_display, &lang);
    let initial_pet: Option<crate::render::pet::PetKind> = match config.tui.pet.as_deref() {
        Some(s) if s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none") => None,
        Some(s) => Some(crate::render::pet::PetKind::from_name(s).unwrap_or_default()),
        None => Some(crate::render::pet::PetKind::default()),
    };

    let mut app = App {
        input: String::new(),
        cursor: 0,
        input_selection_anchor: None,
        messages: vec![ChatMessage {
            role: "welcome".to_string(),
            content: welcome,
        }],
        scroll: 0,
        drag_last_y: None,
        engine,
        mcp_runtime,
        config,
        provider_name,
        provider_mode,
        cwd: cwd_display,
        is_streaming: false,
        streaming_cache: StreamingCache::new(),
        last_input_tokens: 0,
        last_output_tokens: 0,
        stream_usage: None,
        total_input_tokens: 0,
        total_output_tokens: 0,
        usage_windows,
        stream_rate_limits: None,
        oauth_poll_rx: None,
        oauth_poll_cancel: None,
        polled_rate_limits_at: None,
        frame: 0,
        current_pet: initial_pet,
        pet_click_area: std::cell::Cell::new(None),
        pet_loved_until: None,
        side_panel_scrollbar: std::cell::Cell::new(None),
        side_panel_scrollbar_max: std::cell::Cell::new(0),
        side_panel_scroll_drag: false,
        messages_scrollbar_track: std::cell::Cell::new(None),
        messages_scrollbar_max: std::cell::Cell::new(0),
        messages_scroll_drag: false,
        message_tool_targets: std::cell::RefCell::new(Vec::new()),
        message_change_targets: std::cell::RefCell::new(Vec::new()),
        activity_timeline_start: std::cell::Cell::new(None),
        activity_timeline_len: std::cell::Cell::new(0),
        activity_retry_line: std::cell::Cell::new(None),
        activity_body_area: std::cell::Cell::new(None),
        pasted_chunks: Vec::new(),
        next_paste_id: 0,
        paste_submit_guard_until: None,
        last_input_insert_at: None,
        rapid_insert_chars: 0,
        menu_visible: false,
        menu_selected: 0,
        menu_scroll: 0,
        menu_items: Vec::new(),
        input_history: Vec::new(),
        history_index: None,
        saved_input: String::new(),
        auto_scroll: true,
        pending_action: None,
        bg_tasks: BgTasks::new(),
        pen_edit_pending_arg: None,
        pen_edit_pending_conflict: None,
        overlays: Overlays::new(),
        command_recents: Vec::new(),
        command_favorites: Vec::new(),
        workspace: WorkspaceState::new(),
        skill_registry: code_cli_core::skills::SkillRegistry::load(&cwd),
        active_skills: std::collections::HashSet::new(),
        // command_files removed — slash commands and hooks are unified under skills
        toast: None,
        vim_normal: false,
        cron: None,
        session_start: std::time::Instant::now(),
        estimated_cost: 0.0,
        active_tool: None,
        tool_start_time: None,
        active_tools: Vec::new(),
        current_thinking: String::new(),
        unseen_messages: 0,
        last_ctrl_c: None,
        tools_collapsed: true,
        render_cache: RenderCache::new(),
        perm_rx: None,
        pending_permission: None,
        ask_user_rx: None,
        pending_ask_user: None,
        interview_prompt: None,
        pending_base_url: None,
        pending_api_key: None,
        model_list_cache: std::collections::HashMap::new(),
        history_search: None,
        conversation_search: None,
        terminal_width: 120,
        consensus_workflow: None,
        consensus_review_mode: false,
        pending_consensus_synthesis: None,
        pending_consensus_task: None,
        consensus_status: None,
        swarm_status: None,
        ralph_loop: None,
        plan_pipeline: None,
        pending_decision: None,
        queued_message: None,
        selection: None,
        last_frame_buffer: None,
        dark_theme,
        turn_start: None,
        turn_tool_counts: Vec::new(),
        session_tool_counts: Vec::new(),
        grep_before_graph_in_turn: 0,
        undo_hint_shown: false,
        undo_pending_count: 0,
        pending_tool_inputs: Vec::new(),
        turn_notice: None,
        queued_submit_frame: 0,
        tool_outputs: Vec::new(),
    };

    // Publish initial skill catalog into the engine's system prompt so the
    // model knows what skills exist before the first turn.
    app.sync_skills_to_engine();

    // Seed the cached undo-pending count from any pre-existing journal in
    // this workspace so the status-bar badge is accurate from the first frame.
    crate::commands::refresh_undo_pending_count(&mut app);

    // Spawn Anthropic OAuth quota polling if the active provider is Anthropic.
    // Multi-account gating (ANTHROPIC_API_KEY without CODE_CLI_OAUTH_USAGE_ENABLE) is
    // handled inside `run_polling` itself by transitioning to `PollSnapshot::Disabled`.
    maybe_spawn_oauth_polling(&mut app);

    // SessionStart hook
    let (session_id, session_cwd) = {
        let ctx = app.engine.tool_ctx.read().await;
        (ctx.session_id.clone(), ctx.cwd.display().to_string())
    };
    app.engine
        .hooks
        .fire(
            code_cli_core::hooks::HookEvent::SessionStart,
            &code_cli_core::hooks::HookContext {
                session_id: Some(session_id),
                cwd: Some(session_cwd),
                ..Default::default()
            },
        )
        .await;

    let result = run_app(&mut terminal, &mut app).await;

    // Cancel the OAuth polling task before tearing down the runtime so the
    // background task observes shutdown and exits cleanly.
    if let Some(cancel) = app.oauth_poll_cancel.take() {
        cancel.cancel();
    }

    // SessionEnd hook — fire before auto-save so hooks see the in-flight state.
    let (end_session_id, end_session_cwd) = {
        let ctx = app.engine.tool_ctx.read().await;
        (ctx.session_id.clone(), ctx.cwd.display().to_string())
    };
    app.engine
        .hooks
        .fire(
            code_cli_core::hooks::HookEvent::SessionEnd,
            &code_cli_core::hooks::HookContext {
                session_id: Some(end_session_id),
                cwd: Some(end_session_cwd),
                ..Default::default()
            },
        )
        .await;

    // Auto-save session on exit (best-effort)
    let provider_name = app.provider_name.clone();
    let model = app.engine.model.clone();
    let cwd = app.cwd.clone();
    if let Err(e) = app
        .engine
        .save_session(
            &provider_name,
            &model,
            &cwd,
            &app.session_tool_counts,
            app.grep_before_graph_in_turn,
        )
        .await
    {
        tracing::warn!("Failed to auto-save session on exit: {}", e);
    }

    // Restore terminal — leave alternate screen → mouse off → show cursor → raw mode off.
    // Order matters: `LeaveAlternateScreen` must run before
    // `DisableMouseCapture` returns so the user lands back in their
    // original scrollback (still intact under the alt buffer) with
    // their previous prompt visible.
    let _ = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        DisableBracketedPaste,
        LeaveAlternateScreen,
        crossterm::cursor::Show
    );
    let _ = disable_raw_mode();

    // Print session summary on exit (like original)
    if result.is_ok() {
        let elapsed = app.session_start.elapsed();
        let mins = elapsed.as_secs() / 60;
        let time_str = if mins < 60 {
            format!("{}m", mins)
        } else {
            format!("{}h{}m", mins / 60, mins % 60)
        };
        if app.estimated_cost > 0.0 {
            println!(
                "Session: {} · {} · {}in/{}out tokens",
                time_str,
                code_cli_core::cost::format_cost(app.estimated_cost),
                app.total_input_tokens,
                app.total_output_tokens
            );
        } else if app.total_input_tokens > 0 {
            println!(
                "Session: {} · {}in/{}out tokens",
                time_str, app.total_input_tokens, app.total_output_tokens
            );
        } else {
            println!("Goodbye!");
        }
    }

    result
}

/// Spawn the Anthropic OAuth quota polling task if the active provider is
/// `anthropic` and a task is not already running. Idempotent — safe to call
/// from provider-change handlers.
///
/// The gating for `ANTHROPIC_API_KEY` / `CODE_CLI_OAUTH_USAGE_ENABLE` is enforced
/// inside `run_polling` itself, which transitions to `PollSnapshot::Disabled`
/// when the env vars say to skip. Spawning unconditionally for Anthropic keeps
/// the call sites simple while still honoring user opt-out.
pub(crate) fn maybe_spawn_oauth_polling(app: &mut App) {
    use code_cli_provider::oauth_usage::{PollConfig, PollSnapshot, run_polling};
    use tokio_util::sync::CancellationToken;

    if app.provider_name != "anthropic" {
        return;
    }
    if app.oauth_poll_rx.is_some() {
        return;
    }

    let (tx, rx) = tokio::sync::watch::channel(PollSnapshot::Pending);
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let cfg = PollConfig::default();

    tokio::spawn(async move {
        tokio::select! {
            _ = run_polling(tx, task_cancel.clone(), cfg) => {},
            _ = task_cancel.cancelled() => {},
        }
    });

    app.oauth_poll_rx = Some(rx);
    app.oauth_poll_cancel = Some(cancel);
}

pub(crate) fn sync_runtime_status_state(app: &mut App) {
    app.stream_rate_limits = None;
    app.usage_windows =
        load_usage_windows(&app.provider_name, &app.provider_mode, &app.engine.model);

    if app.provider_name != "anthropic" {
        if let Some(cancel) = app.oauth_poll_cancel.take() {
            cancel.cancel();
        }
        app.oauth_poll_rx = None;
        app.polled_rate_limits_at = None;
    } else if app.oauth_poll_rx.is_none() {
        maybe_spawn_oauth_polling(app);
    }
}
