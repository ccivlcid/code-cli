//! Normal mode key handler.

use super::super::Term;
use super::conversation_search::open_conversation_search;
use super::shared::{
    enter_inserts_newline, handle_ctrl_c, handle_input_editing, handle_scroll_key,
    handle_workspace_key,
};
use crate::{
    ActivityStatus, App, ChatMessage, HistorySearch, handle_slash_command, open_command_palette,
    open_mention_picker, update_menu,
};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use code_cli_provider::ContentBlock;
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_normal(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    terminal: &mut Term,
) -> Option<Result<()>> {
    if handle_workspace_key(app, key) {
        return None;
    }
    if auth_setup_active(app) {
        return handle_auth_setup_input(app, key, event_rx);
    }
    if key.code == KeyCode::Char('?') && key.modifiers == KeyModifiers::NONE {
        app.overlays.help_visible = true;
        return None;
    }
    if let Some(result) = handle_normal_special(app, key, event_rx, terminal) {
        return Some(result);
    }
    if handle_normal_navigation(app, key) {
        return None;
    }
    let half_page = terminal.size().map(|s| s.height / 2).unwrap_or(15) as u32;
    if handle_scroll_key(app, key.code, half_page) {
        return None;
    }
    handle_normal_input(app, key, event_rx)
}

fn handle_auth_setup_input(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    match (key.code, key.modifiers) {
        (KeyCode::Enter, _) if enter_inserts_newline(key) => {}
        (KeyCode::Enter, _) => return normal_submit(app, event_rx),
        _ => {
            handle_input_editing(app, key);
        }
    }
    None
}

fn auth_setup_active(app: &App) -> bool {
    app.pending_base_url.is_some() || app.pending_api_key.is_some()
}

fn handle_normal_navigation(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    match (key.code, key.modifiers) {
        (KeyCode::Up, KeyModifiers::ALT) => normal_navigate_history_up(app),
        (KeyCode::Down, KeyModifiers::ALT) => normal_navigate_history_down(app),
        _ => return false,
    }
    true
}

fn handle_normal_input(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    match (key.code, key.modifiers) {
        (KeyCode::Char('o'), KeyModifiers::CONTROL) => {
            app.tools_collapsed = !app.tools_collapsed;
        }
        (KeyCode::BackTab, _) => {
            crate::cycle_approval_policy(app);
        }
        (KeyCode::Char('/'), KeyModifiers::NONE | KeyModifiers::SHIFT) if app.input.is_empty() => {
            app.input_insert('/');
            update_menu(app);
            app.menu_visible = true;
        }
        (KeyCode::Char('@'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
            app.input_insert('@');
            open_mention_picker(app);
        }
        (KeyCode::Enter, _) if enter_inserts_newline(key) => {
            app.input_insert('\n');
        }
        (KeyCode::Enter, KeyModifiers::NONE) if app.consume_paste_submit_guard() => {}
        (KeyCode::Enter, _)
            if app.pending_base_url.is_some()
                || app.pending_api_key.is_some()
                || !app.input.is_empty() =>
        {
            return normal_submit(app, event_rx);
        }
        _ => {
            handle_input_editing(app, key);
        }
    }
    None
}

fn handle_normal_special(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    _event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    terminal: &mut Term,
) -> Option<Result<()>> {
    if key.modifiers == KeyModifiers::CONTROL
        && let KeyCode::Char(c) = key.code
    {
        return handle_normal_ctrl(app, c, terminal);
    }
    None
}

fn handle_normal_ctrl(app: &mut App, c: char, terminal: &mut Term) -> Option<Result<()>> {
    match c {
        'c' => {
            if let Some(last) = app.last_ctrl_c
                && last.elapsed() < std::time::Duration::from_secs(2)
            {
                return Some(Ok(()));
            }
            handle_ctrl_c(app);
            None
        }
        'd' => Some(Ok(())),
        'r' => {
            start_history_search(app);
            None
        }
        'p' => {
            open_command_palette(app);
            None
        }
        'f' => {
            open_conversation_search(app, terminal);
            None
        }
        'l' => terminal.clear().err().map(|e| Err(e.into())),
        't' => {
            app.open_tool_output_viewer();
            None
        }
        _ => None,
    }
}

fn start_history_search(app: &mut App) {
    if app.input_history.is_empty() {
        return;
    }
    app.history_search = Some(HistorySearch {
        query: String::new(),
        match_index: 0,
        matched_text: String::new(),
    });
}

pub(super) fn normal_submit(
    app: &mut App,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) -> Option<Result<()>> {
    // Take the placeholder-form input (what the user sees in the box), then
    // expand `[Pasted Content N chars]` references back to their real bodies
    // before sending anything downstream. `input_clear` drops the chunks
    // afterwards, so the expansion has to happen here, not after the clear.
    let input = crate::app::input::expand_paste_placeholders(&app.input, &app.pasted_chunks);
    app.input_clear();
    app.history_index = None;
    app.saved_input.clear();
    // Inline base-URL capture comes before API-key capture for Custom Endpoint.
    if app.pending_base_url.is_some()
        && crate::commands::auth_setup::handle_base_url_input(app, &input)
    {
        return None;
    }
    // Inline API-key capture: if /provider asked for a key, the next Enter is
    // the key, not a chat message or slash command.
    if app.pending_api_key.is_some()
        && crate::commands::auth_setup::handle_api_key_input(app, &input)
    {
        return None;
    }
    if input.starts_with('/') {
        app.input_history.push(input.clone());
        let should_exit = handle_slash_command(app, &input);
        if should_exit {
            return Some(Ok(()));
        }
        return None;
    }
    app.input_history.push(input.clone());
    let submitted_input = crate::decision::resolve_pending_decision_input(app, &input);
    if crate::try_start_plan_pipeline(app, event_rx, &submitted_input) {
        return None;
    }
    let cwd = std::path::PathBuf::from(&app.cwd);
    let expanded = crate::mention_expand::expand_mentions(&submitted_input, &cwd);
    let mut display_text = input.clone();
    if !expanded.images.is_empty() {
        display_text.push_str(&crate::mention_expand::format_image_indicator(
            &expanded.images,
        ));
    }
    app.messages.push(ChatMessage {
        role: "user".to_string(),
        content: display_text,
    });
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
    app.jump_to_bottom();
    app.sync_skills_with_query(&submitted_input);
    let content = build_user_content(expanded.text, &expanded.images);
    let (erx, prx, arx) = app.engine.submit_with_content_interactive(content);
    *event_rx = Some(erx);
    app.perm_rx = Some(prx);
    app.ask_user_rx = Some(arx);
    None
}

/// Assemble user-message content blocks: image attachments first (Anthropic
/// recommends images before text), then a single text block carrying the
/// expanded prompt.
fn build_user_content(
    text: String,
    images: &[crate::mention_expand::ImageAttachment],
) -> Vec<ContentBlock> {
    let mut blocks: Vec<ContentBlock> = Vec::with_capacity(images.len() + 1);
    for image in images {
        blocks.push(ContentBlock::image_base64(
            image.media_type.clone(),
            image.base64_data.clone(),
        ));
    }
    blocks.push(ContentBlock::Text { text });
    blocks
}

pub(super) fn normal_navigate_history_up(app: &mut App) {
    if app.input_history.is_empty() {
        app.auto_scroll = false;
        app.scroll = app.scroll.saturating_add(1);
    } else if app.history_index.is_none() {
        app.saved_input = app.input.clone();
        app.history_index = Some(app.input_history.len() - 1);
        app.input_set(app.input_history.last().cloned().unwrap_or_default());
    } else if let Some(idx) = app.history_index.filter(|&i| i > 0) {
        app.history_index = Some(idx - 1);
        app.input_set(app.input_history[idx - 1].clone());
    }
}

pub(super) fn normal_navigate_history_down(app: &mut App) {
    if let Some(idx) = app.history_index {
        if idx + 1 < app.input_history.len() {
            app.history_index = Some(idx + 1);
            app.input_set(app.input_history[idx + 1].clone());
        } else {
            app.history_index = None;
            app.input_set(app.saved_input.clone());
        }
    } else {
        app.scroll = app.scroll.saturating_sub(1);
    }
}
