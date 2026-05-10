//! TUI rendering: top-level layout orchestrator and overlay sequencer.
//!
//! Submodules own the per-region drawing; this module just composes them
//! and applies any post-pass effects (e.g. selection highlight).

use crate::App;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
};

mod input;
mod mcp_ui;
mod messages;
mod overlay_changes;
mod overlay_diff;
mod overlay_picker;
mod overlay_shared;
mod overlay_skills_help;
mod overlay_tool_output;
mod overlay_view;
mod overlays;
pub(crate) mod pet;
mod side_panel;
mod status;
mod status_quota;
mod streaming;
mod toast;

pub(crate) use input::render_input;
pub(crate) use mcp_ui::render_mcp_ui;
pub(crate) use messages::{
    ensure_streaming_stable_heights, render_messages, rendered_line_height, rendered_lines_height,
    update_msg_cache,
};
pub(crate) use overlay_changes::{detail_line_count, render_changes_viewer};
pub(crate) use overlay_picker::render_picker;
pub(crate) use overlay_skills_help::{render_skills_help_overlay, skills_help_max_scroll};
pub(crate) use overlay_tool_output::{render_help_overlay, render_tool_output_viewer};
pub(crate) use overlay_view::render_file_viewer;
pub(crate) use overlays::{
    render_auth_setup_prompt, render_command_menu, render_interview_prompt, render_jump_to_bottom,
    render_permission_prompt,
};
pub(crate) use side_panel::{render_collapsed_workspace_rail, render_side_panel};
pub(crate) use status::render_status_bar;
pub(crate) use streaming::{StreamRenderState, render_streaming_content};
pub(crate) use toast::render_toast;

#[derive(Clone, Copy)]
pub(crate) struct UiAreas {
    pub(crate) messages: Rect,
    pub(crate) side_panel: Option<Rect>,
    pub(crate) input: Rect,
    pub(crate) status: Rect,
}

pub(crate) fn layout_areas(app: &App, area: Rect) -> UiAreas {
    let input_lines = app.input.chars().filter(|c| *c == '\n').count() + 1;
    // Cap the input box at 10 visible lines (was 6). A pasted snippet of
    // 7-10 lines now previews in full instead of being silently scrolled
    // off-screen, while still leaving the messages pane room to breathe
    // on small terminals (Layout::Min(1) on the messages slot keeps the
    // chat readable when the input gets large).
    let input_height = (input_lines as u16).clamp(1, 10) + 2; // +2 for top/bottom border
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),               // content
            Constraint::Length(input_height), // input box
            Constraint::Length(1),            // status bar
        ])
        .split(area);

    let content = chunks[0];
    let side_width = 46u16.min(content.width / 3).max(32);
    let can_show_side_panel = app.workspace.side_panel_visible
        && content.width >= 100
        && content.width.saturating_sub(side_width) >= 64;

    let (messages, side_panel) = if can_show_side_panel {
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(64), Constraint::Length(side_width)])
            .split(content);
        (panes[0], Some(panes[1]))
    } else {
        (content, None)
    };

    UiAreas {
        messages,
        side_panel,
        input: chunks[1],
        status: chunks[2],
    }
}

/// Render the full TUI in z-order (back to front). When two overlays would
/// occupy the same cells, later draws win; when they should be **mutually**
/// exclusive (e.g. the turn notice hides while a permission prompt is open),
/// the gating belongs in the `if` predicates below — never in the inner
/// renderer — so callers can audit the policy in one place.
///
/// Z-order policy (low → high):
/// 1. Base panes: messages, side panel (or collapsed rail), input, status
/// 2. Auto-overlays driven by app state with no input focus:
///    `jump_to_bottom`, `turn_notice` (suppressed when a permission prompt is
///    pending so it doesn't double-stack with the dialog),
///    `command_menu`, `picker`, `mcp_ui`, `tool_output_viewer`,
///    `help_overlay`, `toast`
/// 3. Selection highlight (background-only repaint over everything below it)
/// 4. **Permission prompt** — drawn last so it always wins; key dispatch in
///    `event::dispatch_key` mirrors this by routing keys to it first.
pub(crate) fn ui(f: &mut Frame, app: &App) {
    let areas = layout_areas(app, f.area());

    app.pet_click_area.set(None);

    render_messages(f, app, areas.messages);
    if let Some(side_panel) = areas.side_panel {
        render_side_panel(f, app, side_panel);
    } else {
        render_collapsed_workspace_rail(f, app, f.area());
    }
    render_input(f, app, areas.input);
    render_status_bar(f, app, areas.status);

    if !app.auto_scroll && app.scroll > 0 {
        render_jump_to_bottom(f, app, areas.messages);
    }

    // The turn-progress notice now lives in the bottom status bar (see
    // `render::status::turn_notice_segment`) so it can no longer cover the
    // input box / last-message area. Spinner animation is driven by the
    // event loop's existing per-frame redraw, gated by `is_streaming`.

    if app.menu_visible && !app.menu_items.is_empty() {
        render_command_menu(f, app, areas.input);
    }

    if app.overlays.picker.is_some() {
        render_picker(f, app, areas.messages);
    }

    if app.overlays.mcp_ui.is_some() {
        render_mcp_ui(f, app, areas.messages);
    }

    if app.overlays.tool_output_viewer.is_some() {
        render_tool_output_viewer(f, app, areas.messages);
    }

    if app.overlays.changes_viewer.is_some() {
        render_changes_viewer(f, app, areas.messages);
    }

    if app.overlays.file_viewer.is_some() {
        render_file_viewer(f, app, areas.messages);
    }

    if app.overlays.help_visible {
        render_help_overlay(f, app, areas.messages);
    }

    if app.overlays.skills_help_visible {
        render_skills_help_overlay(f, app, areas.messages);
    }

    if app.toast.is_some() {
        render_toast(f, app, areas.messages);
    }

    if app.pending_permission.is_none()
        && app.pending_base_url.is_none()
        && app.pending_api_key.is_none()
        && app
            .interview_prompt
            .as_ref()
            .is_some_and(|p| p.question.is_some())
    {
        render_interview_prompt(f, app, areas.messages);
    }

    // Selection highlight overlay: modify background only, preserve text.
    if let Some(sel) = &app.selection
        && sel.has_extent()
    {
        let sel_style = Style::default().bg(Color::Rgb(38, 79, 120));
        let msgs = areas.messages;
        let msgs_right = msgs.x + msgs.width;
        let min_row = sel.min_row();
        let max_row = sel.max_row();

        if min_row == max_row {
            let l = sel.start_col.min(sel.end_col);
            let r = sel.start_col.max(sel.end_col);
            paint_sel_row(f, msgs, min_row, l, r, sel_style);
        } else {
            let (top_col, bot_col) = sel.anchor_cols();
            paint_sel_row(f, msgs, min_row, top_col, msgs_right, sel_style);
            for row in (min_row + 1)..max_row {
                paint_sel_row(f, msgs, row, msgs.x, msgs_right, sel_style);
            }
            paint_sel_row(f, msgs, max_row, msgs.x, bot_col, sel_style);
        }
    }

    if app.pending_permission.is_some() {
        render_permission_prompt(f, app, areas.messages);
    } else if app.pending_base_url.is_some() || app.pending_api_key.is_some() {
        render_auth_setup_prompt(f, app, areas.messages);
    }
}

/// Apply `style` as background on the given row segment, clamped to `area`.
fn paint_sel_row(f: &mut Frame, area: Rect, row: u16, left: u16, right: u16, style: Style) {
    if row < area.y || row >= area.y + area.height {
        return;
    }
    let l = left.max(area.x);
    let r = right.min(area.x + area.width);
    if l >= r {
        return;
    }
    let band = Rect {
        x: l,
        y: row,
        width: r - l,
        height: 1,
    };
    f.buffer_mut().set_style(band, style);
}

#[cfg(test)]
mod terminal_snapshot_tests {
    use super::*;
    use crate::{
        App, BgTasks, ChatMessage, InterviewPrompt, Overlays, RenderCache, StreamingCache,
        UsageWindowTotals, WorkspaceState, set_theme_dark,
    };
    use async_trait::async_trait;
    use code_cli_core::{AppConfig, Engine, config::ProviderEntry};
    use code_cli_provider::{
        CompletionRequest, LlmProvider, ProviderError, StreamResult, TokenUsage,
    };
    use code_cli_tools::{ToolRegistry, mcp_runtime::McpRuntime};
    use futures::stream;
    use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
    use std::{collections::HashMap, sync::Arc, time::Duration};

    struct RenderTestProvider;

    #[async_trait]
    impl LlmProvider for RenderTestProvider {
        fn name(&self) -> &str {
            "openai"
        }

        async fn stream_completion(
            &self,
            _request: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            Ok(Box::pin(stream::empty()))
        }

        fn context_window(&self, _model: &str) -> u32 {
            128_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            16_384
        }
    }

    fn render_test_config() -> AppConfig {
        let mut config = AppConfig::default();
        let mut openai = ProviderEntry::default_for("openai");
        openai.mode = "api".to_string();
        openai.model = "gpt-test".to_string();
        config.provider.default = "openai".to_string();
        config.provider.openai = Some(openai);
        config.tui.pet = Some("off".to_string());
        config
    }

    fn render_test_app() -> App {
        let config = render_test_config();
        let provider: Arc<dyn LlmProvider> = Arc::new(RenderTestProvider);
        let registry = Arc::new(ToolRegistry::new());
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let cwd_display = cwd.display().to_string();
        let engine = Engine::new(provider, registry, &config, cwd.clone());
        set_theme_dark(true);

        App {
            input: String::new(),
            cursor: 0,
            input_selection_anchor: None,
            messages: vec![ChatMessage {
                role: "welcome".to_string(),
                content: "code-cli render test".to_string(),
            }],
            scroll: 0,
            drag_last_y: None,
            engine,
            mcp_runtime: Arc::new(McpRuntime::new()),
            config,
            provider_name: "openai".to_string(),
            provider_mode: "api".to_string(),
            cwd: cwd_display,
            is_streaming: false,
            streaming_cache: StreamingCache::new(),
            last_input_tokens: 0,
            last_output_tokens: 0,
            stream_usage: None,
            total_input_tokens: 0,
            total_output_tokens: 0,
            usage_windows: UsageWindowTotals::default(),
            stream_rate_limits: None,
            oauth_poll_rx: None,
            oauth_poll_cancel: None,
            polled_rate_limits_at: None,
            frame: 0,
            current_pet: None,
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
            skill_registry: code_cli_core::skills::SkillRegistry::default(),
            active_skills: std::collections::HashSet::new(),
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
            model_list_cache: HashMap::new(),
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
            dark_theme: true,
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
        }
    }

    fn render_app_to_text(app: &mut App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test terminal");
        let root = Rect::new(0, 0, width, height);
        let areas = layout_areas(app, root);
        update_msg_cache(app, areas.messages.width);
        ensure_streaming_stable_heights(app, areas.messages.width);
        terminal.draw(|f| ui(f, app)).expect("render frame");
        buffer_to_text(terminal.backend().buffer())
    }

    fn render_side_panel_to_text(app: &mut App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test terminal");
        terminal
            .draw(|f| {
                let area = f.area();
                render_side_panel(f, app, area);
            })
            .expect("render side panel");
        buffer_to_text(terminal.backend().buffer())
    }

    fn buffer_to_text(buffer: &Buffer) -> String {
        let area = buffer.area;
        let mut rows = Vec::with_capacity(area.height as usize);
        for y in area.y..area.bottom() {
            let mut row = String::new();
            for x in area.x..area.right() {
                if let Some(cell) = buffer.cell((x, y)) {
                    row.push_str(cell.symbol());
                }
            }
            rows.push(row.trim_end().to_string());
        }
        rows.join("\n")
    }

    #[test]
    fn terminal_snapshot_shows_live_provider_token_throughput() {
        let mut app = render_test_app();
        app.is_streaming = true;
        app.turn_start = Some(std::time::Instant::now() - Duration::from_secs(2));
        app.streaming_cache.response = "Streaming answer with visible text.".to_string();
        app.stream_usage = Some(TokenUsage {
            input_tokens: 900,
            output_tokens: 40,
            cache_read_tokens: None,
            cache_creation_tokens: None,
        });

        let screen = render_app_to_text(&mut app, 140, 36);

        assert!(screen.contains("Streaming answer with visible text."));
        assert!(screen.contains("tok/s"));
        assert!(
            !screen.contains("~"),
            "provider usage should render exact live throughput, not the char-count fallback:\n{screen}"
        );
    }

    #[test]
    fn terminal_snapshot_shows_completed_response_metric_row() {
        let mut app = render_test_app();
        app.workspace.record_response_metrics(
            "openai/gpt-test | total 2.0s | first 300ms | 25.0 tok/s | usage 55 tok",
        );

        let screen = render_side_panel_to_text(&mut app, 120, 28);

        assert!(screen.contains("Timeline"));
        assert!(screen.contains("Response"));
        assert!(screen.contains("openai/gpt-test"));
        assert!(screen.contains("first 300ms"));
        assert!(screen.contains("25.0 tok/s"));
        assert!(screen.contains("usage 55 tok"));
    }

    #[test]
    fn terminal_snapshot_shows_interview_prompt_overlay() {
        let mut app = render_test_app();
        app.interview_prompt = Some(InterviewPrompt {
            spec_path: ".code-cli/specs/deep-interview-analysis.md".to_string(),
            project_kind: "brownfield".to_string(),
            header: Some(
                "Round 1 | Targeting: Goal Clarity | Why: broad | Ambiguity: 100%".to_string(),
            ),
            question: Some(
                "Which analysis direction is closest?\n\n1. Code structure\n2. Performance"
                    .to_string(),
            ),
        });

        let screen = render_app_to_text(&mut app, 120, 32);

        assert!(screen.contains("Interview"));
        assert!(screen.contains("brownfield interview"));
        assert!(screen.contains("Which analysis direction is closest?"));
        assert!(screen.contains("Answer Interview"));
    }
}
