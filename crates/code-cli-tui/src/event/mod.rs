//! Top-level TUI event loop and key dispatcher.

use crate::profile::FrameProfiler;
use crate::{
    App, PendingAction, ensure_streaming_stable_heights, layout_areas, ui, update_menu,
    update_msg_cache,
};
use anyhow::Result;
use code_cli_core::query::TurnEvent;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::Rect;

pub(crate) mod clipboard_image;
mod keys;
mod mouse;
mod paste_native;
mod picker;

use crate::actions::{
    handle_pending_actions, poll_ask_user_prompts, poll_background_tasks, poll_cron_tasks,
    poll_pen_events, poll_pen_prep, poll_permissions,
};
use crate::stream::drain_stream_events;
use keys::{
    handle_key_ask_user, handle_key_changes_viewer, handle_key_conversation_search,
    handle_key_file_viewer, handle_key_history_search, handle_key_mcp_ui, handle_key_menu,
    handle_key_normal, handle_key_permission, handle_key_picker, handle_key_streaming,
    handle_key_tool_output_viewer, handle_key_vim_normal,
};
// Re-exported so siblings outside `event/` (notably `actions::pending`, which
// handles the `/talk` interject path) can reach into the streaming-mode cancel
// flow without making the whole `keys` submodule public.
pub(crate) use keys::cancel_streaming;
use mouse::handle_mouse_event;

/// Concrete terminal type used everywhere in event handling.
pub(crate) type Term = ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>;

pub(crate) async fn run_app(terminal: &mut Term, app: &mut App) -> Result<()> {
    let mut event_rx: Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>> = None;
    // Single source of truth for "should we redraw this iteration?".
    // Set true when any visible state could have changed; cleared after draw.
    let mut dirty = true;
    // Frame-time profiler. Disabled unless `CODE_CLI_PROFILE_FRAMES` is set;
    // when disabled every span call is a single branch and zero allocations.
    let mut profiler = FrameProfiler::from_env();

    loop {
        let frame_start = profiler.start();
        let mut was_dirty = false;
        app.frame = app.frame.wrapping_add(1);
        maybe_submit_queued(app);
        if expire_toast(app) {
            dirty = true;
        }
        if app.expire_turn_notice() {
            dirty = true;
        }
        if app.expire_consensus_status() {
            dirty = true;
        }
        if app.expire_swarm_status() {
            dirty = true;
        }
        // Pet "loved" reaction expires after the configured window — redraw
        // once so the pet visibly drops back to its normal mood without
        // waiting for the next animation tick.
        if let Some(until) = app.pet_loved_until
            && std::time::Instant::now() >= until
        {
            app.pet_loved_until = None;
            dirty = true;
        }

        let had_pending = app.pending_action.is_some();
        if let Some(result) = handle_pending_actions(app, &mut event_rx).await {
            return result;
        }
        if had_pending {
            dirty = true;
        }

        let msgs_before = app.messages.len();
        let perm_before = app.pending_permission.is_some();
        let t = profiler.start();
        poll_background_tasks(app);
        poll_pen_events(app);
        poll_pen_prep(app);
        poll_cron_tasks(app);
        poll_permissions(app);
        poll_ask_user_prompts(app);
        crate::commands::model_discovery::poll_model_fetch_results(app);
        profiler.record("polling_all", t);
        // bg_label changes always coincide with msgs.len changes
        // (every poll_background_tasks branch that touches bg_label also
        // pushes a system message via push_system_msg) or with a
        // pending_action turnover, so a direct compare here is redundant
        // and only burns a String clone per iteration.
        if app.messages.len() != msgs_before || app.pending_permission.is_some() != perm_before {
            dirty = true;
        }

        app.trim_messages();
        app.trim_history();
        // Read terminal size once per iteration: we both track width changes
        // for layout invalidation and (when dirty) hand it to the renderer.
        // Two calls into the backend per iteration was wasted ioctl traffic.
        let term_size = terminal.size().ok();
        if let Some(size) = term_size {
            if app.terminal_width != size.width {
                dirty = true;
            }
            app.terminal_width = size.width;
        }

        // Animation: cursor color cycles every 4 frames, shimmer every 8,
        // and the status-bar spinner advances every 2 frames. Marking the
        // frame dirty on every spinner step keeps the animation visibly
        // moving even when no new content arrives — `app.is_streaming`
        // gates it so idle screens stay quiet.
        if app.is_streaming && app.frame.is_multiple_of(2) {
            dirty = true;
        }
        // Pet animation: nudge a redraw every 14 ticks while the side panel
        // is open so the mascot keeps blinking during idle.
        if app.workspace.side_panel_visible && app.frame.is_multiple_of(14) {
            dirty = true;
        }

        if dirty {
            was_dirty = true;
            let size = match term_size {
                Some(size) => size,
                None => terminal.size()?,
            };
            let root = Rect {
                x: 0,
                y: 0,
                width: size.width,
                height: size.height,
            };
            let areas = layout_areas(app, root);
            let t = profiler.start();
            update_msg_cache(app, areas.messages.width);
            profiler.record("update_msg_cache", t);
            let t = profiler.start();
            ensure_streaming_stable_heights(app, areas.messages.width);
            profiler.record("ensure_stream_heights", t);
            let keep_frame_buffer = app.selection.is_some();
            let t = profiler.start();
            let frame = terminal.draw(|f| ui(f, app))?;
            profiler.record("terminal_draw", t);
            if keep_frame_buffer {
                app.last_frame_buffer = Some(frame.buffer.clone());
            } else {
                app.last_frame_buffer = None;
            }
            dirty = false;
        }

        // Streaming uses 16 ms (60 FPS) to match typical SSE delta cadence
        // without burning CPU at 125 FPS. Idle drops to 50 ms.
        let poll_ms = if app.is_streaming { 16 } else { 50 };
        let t = profiler.start();
        let has_terminal_event = event::poll(std::time::Duration::from_millis(poll_ms))?;
        profiler.record("event_poll", t);
        let t = profiler.start();
        if drain_stream_events(app, &mut event_rx) {
            dirty = true;
        }
        profiler.record("drain_stream_events", t);

        if !has_terminal_event {
            profiler.record("frame_total", frame_start);
            profiler.end_frame(was_dirty);
            continue;
        }
        // OS-native paste detection (Windows): when the console input
        // queue starts with paste-injected key events (`wVirtualKeyCode
        // == 0`), drain the entire run ourselves and synthesize a single
        // `Event::Paste`. This makes paste delivery deterministic
        // regardless of OS scheduling — no timing-based race for the
        // synthetic-burst detector to lose. On other platforms the call
        // is a no-op and we read normally; bracketed paste already gives
        // those terminals a single `Event::Paste` for free.
        let ev = if let Some(paste) = paste_native::try_drain_paste() {
            paste
        } else {
            event::read()?
        };
        dirty = true;

        // Synthetic-paste detection. Terminals without working bracketed
        // paste (legacy conhost, screen, several SSH/RDP setups) deliver a
        // single user paste as a flood of individual key events. The
        // dispatch path treats each `Char` as a separate keystroke and each
        // `Enter` as a submit, which both garbles the input box and
        // (during streaming) floods the chat with "A message is already
        // queued" toasts.
        //
        // We have to differentiate a paste burst from real typing without
        // any explicit boundary marker. Two observations make it tractable:
        //  - A single keystroke has no follow-on event for tens of ms; a
        //    paste has the next character available within a few ms.
        //  - Once we know we're in a burst, OS-level chunking can leave
        //    short gaps (10-25 ms) between chunks of the same paste.
        //
        // So: every paste-eligible key enters this block. We wait briefly
        // (8 ms) for a follow-up event — if none arrives, the keystroke
        // was solo and dispatches normally (the wait is below the ~100 ms
        // human reaction threshold, so typing still feels instant). If a
        // follow-up arrives we're in a burst and drain with a 30 ms window
        // per char until silence, which spans typical inter-chunk gaps
        // without adding noticeable latency. The outer ZERO-poll guard the
        // previous version used was the bug: it failed whenever the
        // terminal happened to send the first char alone, then more chars
        // a few ms later — those first chars fell through to single-key
        // dispatch and got inserted raw, scattering raw text and
        // placeholders through the same buffer.
        if let Some(seed) = paste_eligible_char(&ev) {
            // SOLO is generously sized: Windows conhost (no bracketed paste)
            // can deliver a single paste with > 8 ms between the first two
            // chars, which used to fall through to single-key dispatch and
            // make every char insert via `input_insert(c)`. 25 ms is still
            // well under human reaction time so typing feels instant, but
            // wide enough to catch slow OS event delivery during a paste.
            const SOLO_WINDOW: std::time::Duration = std::time::Duration::from_millis(25);
            const BURST_WINDOW: std::time::Duration = std::time::Duration::from_millis(30);
            let mut buf = String::from(seed);
            let mut tail: Option<Event> = None;
            loop {
                let timeout = if buf.chars().count() <= 1 {
                    SOLO_WINDOW
                } else {
                    BURST_WINDOW
                };
                if !event::poll(timeout)? {
                    break;
                }
                let next = event::read()?;
                if let Some(ch) = paste_eligible_char(&next) {
                    buf.push(ch);
                    // The moment we know a second paste-eligible char
                    // followed the seed, this is a burst — not a solo
                    // keystroke. Arm the Enter-submit guard immediately
                    // so any leftover newline that arrives in a later
                    // outer-loop iteration cannot fire `queue_input_message`
                    // / `normal_submit` before `handle_paste_event` runs.
                    if buf.chars().count() == 2 {
                        app.extend_paste_submit_guard();
                    }
                } else {
                    tail = Some(next);
                    break;
                }
            }
            if buf.chars().count() >= 2 {
                handle_paste_event(app, &buf);
            } else if let Event::Key(key) = ev
                && key.kind == KeyEventKind::Press
                && let Some(result) = dispatch_key(app, key, &mut event_rx, terminal)
            {
                return result;
            }
            if let Some(tail_ev) = tail
                && let Some(result) =
                    dispatch_terminal_event(app, tail_ev, &mut event_rx, terminal)?
            {
                return result;
            }
            profiler.record("frame_total", frame_start);
            profiler.end_frame(was_dirty);
            continue;
        }

        if let Some(result) = dispatch_terminal_event(app, ev, &mut event_rx, terminal)? {
            return result;
        }
        profiler.record("frame_total", frame_start);
        profiler.end_frame(was_dirty);
    }
}

/// Route a single decoded terminal event through the appropriate handler.
/// Returns `Some(Ok(()))` only when the dispatcher signals "exit the loop"
/// (currently just key dispatch on quit commands); `None` means keep going.
fn dispatch_terminal_event(
    app: &mut App,
    ev: Event,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    terminal: &mut Term,
) -> Result<Option<Result<()>>> {
    if let Event::Mouse(mouse) = ev {
        handle_mouse_event(app, mouse, terminal)?;
        return Ok(None);
    }
    if let Event::Paste(text) = ev {
        handle_paste_event(app, &text);
        return Ok(None);
    }
    if let Event::Key(key) = ev
        && key.kind == KeyEventKind::Press
        && let Some(result) = dispatch_key(app, key, event_rx, terminal)
    {
        return Ok(Some(result));
    }
    Ok(None)
}

/// Try to attach a clipboard image when the active prompt receives an
/// empty bracketed-paste burst (most often "Ctrl+V with an image-only
/// clipboard"). Reuses the modal-context gates from text paste so the
/// fallback never fires on top of an overlay/permission prompt where an
/// inserted mention would be confusing. Silent on Empty by design — this
/// is a fallback, not a primary command.
fn try_image_paste_fallback(app: &mut App) {
    if app.pending_permission.is_some()
        || app.overlays.help_visible
        || app.overlays.skills_help_visible
        || app.overlays.tool_output_viewer.is_some()
        || app.overlays.changes_viewer.is_some()
        || app.overlays.file_viewer.is_some()
        || app.history_search.is_some()
        || app.conversation_search.is_some()
        || app.overlays.picker.is_some()
        || (app.config.tui.vim_mode && app.vim_normal)
    {
        return;
    }
    let _ = crate::commands::try_paste_clipboard_image(app);
}

/// Classify a terminal event as a single character that belongs in a paste
/// burst. Returns `Some(ch)` for plain printable keys plus `Enter` (newline)
/// and `Tab`; rejects everything carrying Ctrl/Alt so command shortcuts
/// (Ctrl+C, Alt+Enter, etc.) keep their semantics during a burst.
fn paste_eligible_char(ev: &Event) -> Option<char> {
    let Event::Key(key) = ev else {
        return None;
    };
    if key.kind != KeyEventKind::Press {
        return None;
    }
    let allowed = KeyModifiers::SHIFT;
    if !(key.modifiers - allowed).is_empty() {
        return None;
    }
    match key.code {
        KeyCode::Char(c) => Some(c),
        KeyCode::Enter => Some('\n'),
        KeyCode::Tab => Some('\t'),
        _ => None,
    }
}

fn expire_toast(app: &mut App) -> bool {
    if let Some(toast) = &app.toast
        && std::time::Instant::now() >= toast.expires_at
    {
        app.toast = None;
        return true;
    }
    false
}

/// Submit deferred queued message after frame delay.
fn maybe_submit_queued(app: &mut App) {
    if app.queued_submit_frame > 0 && app.frame >= app.queued_submit_frame && !app.is_streaming {
        app.queued_submit_frame = 0;
        if let Some(queued) = app.queued_message.take() {
            app.pending_action = Some(PendingAction::AliasSubmit(queued));
        }
    }
}

/// Route a key press to the appropriate mode handler.
fn dispatch_key(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
    terminal: &mut Term,
) -> Option<Result<()>> {
    if app.pending_permission.is_some() {
        handle_key_permission(app, key);
        return None;
    }
    if app.pending_ask_user.is_some() {
        handle_key_ask_user(app, key);
        return None;
    }
    if app.pending_base_url.is_some() && key.code == crossterm::event::KeyCode::Esc {
        crate::commands::auth_setup::cancel_base_url_capture(app);
        app.input_clear();
        return None;
    }
    if app.pending_api_key.is_some() && key.code == crossterm::event::KeyCode::Esc {
        crate::commands::auth_setup::cancel_key_capture(app);
        app.input_clear();
        return None;
    }
    if app.overlays.help_visible {
        if matches!(
            key.code,
            crossterm::event::KeyCode::Esc | crossterm::event::KeyCode::Char('?')
        ) {
            app.overlays.help_visible = false;
        }
        return None;
    }
    if app.overlays.skills_help_visible {
        match key.code {
            crossterm::event::KeyCode::Esc => app.overlays.skills_help_visible = false,
            crossterm::event::KeyCode::PageDown => {
                let max = crate::render::skills_help_max_scroll(app, 16);
                app.overlays.skills_help_scroll = (app.overlays.skills_help_scroll + 8).min(max);
            }
            crossterm::event::KeyCode::PageUp => {
                app.overlays.skills_help_scroll = app.overlays.skills_help_scroll.saturating_sub(8);
            }
            crossterm::event::KeyCode::Down => {
                let max = crate::render::skills_help_max_scroll(app, 16);
                app.overlays.skills_help_scroll = (app.overlays.skills_help_scroll + 1).min(max);
            }
            crossterm::event::KeyCode::Up => {
                app.overlays.skills_help_scroll = app.overlays.skills_help_scroll.saturating_sub(1);
            }
            crossterm::event::KeyCode::Home => app.overlays.skills_help_scroll = 0,
            crossterm::event::KeyCode::End => {
                app.overlays.skills_help_scroll = crate::render::skills_help_max_scroll(app, 16);
            }
            _ => {}
        }
        return None;
    }
    if app.overlays.tool_output_viewer.is_some() {
        handle_key_tool_output_viewer(app, key);
        return None;
    }
    if app.overlays.changes_viewer.is_some() {
        handle_key_changes_viewer(app, key);
        return None;
    }
    if app.overlays.file_viewer.is_some() {
        handle_key_file_viewer(app, key);
        return None;
    }
    if app.history_search.is_some() {
        handle_key_history_search(app, key);
        return None;
    }
    if app.conversation_search.is_some() {
        handle_key_conversation_search(app, key, terminal);
        return None;
    }
    if app.overlays.mcp_ui.is_some() {
        handle_key_mcp_ui(app, key);
        return None;
    }
    if app.overlays.picker.is_some() {
        if let Some(r) = handle_key_picker(app, key, event_rx) {
            return Some(r);
        }
        return None;
    }
    if app.menu_visible {
        return handle_key_menu(app, key, event_rx);
    }
    if app.is_streaming {
        return handle_key_streaming(app, key, event_rx);
    }
    if app.config.tui.vim_mode && app.vim_normal {
        return handle_key_vim_normal(app, key, event_rx);
    }
    if app.config.tui.vim_mode && key.code == crossterm::event::KeyCode::Esc {
        app.vim_normal = true;
        return None;
    }
    // Ctrl+V image fallback on the KeyEvent path. paste_native already
    // synthesises Event::Paste(text) when the clipboard has text — that
    // path never reaches here. When the clipboard holds ONLY an image (no
    // text representation), Windows console emits zero paste-injected
    // events, paste_native skips, and Ctrl+V flows through as a regular
    // key event — that is the case we catch here. Always consume so
    // a no-image-no-text Ctrl+V does not insert a literal 'v' into the
    // prompt.
    if key.modifiers == crossterm::event::KeyModifiers::CONTROL
        && key.code == crossterm::event::KeyCode::Char('v')
    {
        try_image_paste_fallback(app);
        return None;
    }
    handle_key_normal(app, key, event_rx, terminal)
}

fn handle_paste_event(app: &mut App, text: &str) {
    if text.is_empty() {
        // Empty paste burst — most often Ctrl+V with an image-only
        // clipboard (terminals deliver an empty bracketed-paste sequence
        // when the clipboard has no text representation). Try image
        // capture as a fallback so users get one-key image attach without
        // having to type `/paste`. Silent on Empty so legitimate "nothing
        // to paste" cases stay quiet.
        try_image_paste_fallback(app);
        return;
    }
    if app.pending_permission.is_some()
        || app.overlays.help_visible
        || app.overlays.skills_help_visible
        || app.overlays.tool_output_viewer.is_some()
        || app.overlays.changes_viewer.is_some()
        || app.overlays.file_viewer.is_some()
        || app.history_search.is_some()
        || app.conversation_search.is_some()
    {
        return;
    }
    let cleaned = sanitize_pasted_text(text);
    if cleaned.is_empty() {
        return;
    }
    if let Some(ui) = &mut app.overlays.mcp_ui {
        // The MCP wizard is a small overlay; placeholder UX would be
        // confusing there, so always inline.
        ui.insert_str(&cleaned);
        return;
    }
    if app.overlays.picker.is_some() {
        return;
    }
    if app.config.tui.vim_mode && app.vim_normal {
        return;
    }

    let was_empty = app.input.is_empty();
    // Any paste arms the Enter-submit guard, regardless of whether it goes
    // through the placeholder path or lands inline. A single user paste on
    // Windows conhost can be delivered as several events with > 25 ms gaps
    // between them; if the burst breaks at a non-newline boundary, the
    // newline that comes later arrives as a solo `KeyCode::Enter` and
    // would otherwise queue/submit half of the paste. `stash_paste_chunk`
    // re-extends this guard from inside the placeholder path.
    app.extend_paste_submit_guard();
    // Anything large enough to drown the input box gets stashed and replaced
    // with a `[Pasted text #N …]` placeholder; small pastes land inline so
    // the user can see them in context.
    let to_insert = if crate::app::input::paste_warrants_placeholder(&cleaned) {
        app.stash_paste_chunk(cleaned)
    } else {
        cleaned
    };
    app.input_insert_str(&to_insert);

    if app.pending_base_url.is_some() || app.pending_api_key.is_some() {
        return;
    }

    if app.menu_visible || (was_empty && app.input.starts_with('/')) {
        app.menu_visible = app.input.starts_with('/');
        if app.menu_visible {
            update_menu(app);
        }
    }
}

/// Make bracketed-paste content safe for the input buffer and the terminal.
///
/// Terminals deliver clipboard contents verbatim, including line endings the
/// host OS uses (CRLF on Windows, lone CR from some macOS apps) and C0
/// control bytes. Inserting them as-is breaks the input box: ratatui emits
/// the raw `\r` mid-row, the terminal interprets it as carriage return, and
/// subsequent characters overwrite from column 0 — visually mangling long
/// pastes. Other C0 controls (NUL/BEL/ESC) are similarly unsafe.
///
/// Strategy:
/// 1. Normalize `\r\n` and lone `\r` to `\n` so line counts and cursor math
///    agree with the visible glyphs.
/// 2. Expand `\t` to four spaces so `unicode_width` (which reports tab as
///    width 0) and the rendered column stay in sync.
/// 3. Strip other C0 controls and DEL — they never produce visible output
///    and can derail the terminal escape state.
fn sanitize_pasted_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            '\n' => out.push('\n'),
            '\t' => out.push_str("    "),
            c if (c as u32) < 0x20 => {} // remaining C0 controls
            '\u{7f}' => {}               // DEL
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod paste_eligible_tests {
    use super::paste_eligible_char;
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent};

    fn key(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> Event {
        Event::Key(KeyEvent::new_with_kind(code, modifiers, kind))
    }

    /// Plain Char/Enter/Tab keypresses with no modifier are the body of any
    /// synthetic paste burst — they must round-trip into the buffer.
    #[test]
    fn plain_chars_enter_and_tab_are_part_of_a_burst() {
        assert_eq!(
            paste_eligible_char(&key(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
                KeyEventKind::Press
            )),
            Some('a')
        );
        assert_eq!(
            paste_eligible_char(&key(
                KeyCode::Enter,
                KeyModifiers::NONE,
                KeyEventKind::Press
            )),
            Some('\n')
        );
        assert_eq!(
            paste_eligible_char(&key(KeyCode::Tab, KeyModifiers::NONE, KeyEventKind::Press)),
            Some('\t')
        );
    }

    /// Shift is the only modifier we tolerate — capital letters land in
    /// pastes verbatim. Ctrl/Alt-anything is a command shortcut and must
    /// terminate the burst so it dispatches normally.
    #[test]
    fn shift_passes_through_other_modifiers_break_the_burst() {
        assert_eq!(
            paste_eligible_char(&key(
                KeyCode::Char('A'),
                KeyModifiers::SHIFT,
                KeyEventKind::Press
            )),
            Some('A')
        );
        assert!(
            paste_eligible_char(&key(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL,
                KeyEventKind::Press
            ))
            .is_none()
        );
        assert!(
            paste_eligible_char(&key(KeyCode::Enter, KeyModifiers::ALT, KeyEventKind::Press))
                .is_none()
        );
    }

    /// Key Release / Repeat events look identical to Press at the
    /// application level on some Windows backends; only Press should feed
    /// the paste burst, otherwise a held-down key gets mistaken for a paste.
    #[test]
    fn release_and_repeat_events_are_ignored() {
        assert!(
            paste_eligible_char(&key(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
                KeyEventKind::Release
            ))
            .is_none()
        );
        assert!(
            paste_eligible_char(&key(
                KeyCode::Char('a'),
                KeyModifiers::NONE,
                KeyEventKind::Repeat
            ))
            .is_none()
        );
    }

    /// Non-character keys (arrows, function keys, etc.) and non-key events
    /// (mouse, resize) end the burst so they go through their dedicated
    /// handlers instead of being silently dropped into the input buffer.
    #[test]
    fn non_character_keys_and_other_events_terminate_the_burst() {
        assert!(
            paste_eligible_char(&key(KeyCode::Left, KeyModifiers::NONE, KeyEventKind::Press))
                .is_none()
        );
        assert!(
            paste_eligible_char(&key(KeyCode::F(5), KeyModifiers::NONE, KeyEventKind::Press))
                .is_none()
        );
        let mouse = Event::Mouse(MouseEvent {
            kind: crossterm::event::MouseEventKind::Moved,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::NONE,
        });
        assert!(paste_eligible_char(&mouse).is_none());
        assert!(paste_eligible_char(&Event::Resize(80, 24)).is_none());
    }
}

#[cfg(test)]
mod paste_tests {
    use super::sanitize_pasted_text;

    /// Regression: a Windows clipboard paste arrives with `\r\n` between
    /// lines. If we leave the `\r` in the buffer, `split('\n')` keeps it at
    /// each line tail and the renderer emits it to the terminal, which
    /// interprets it as carriage return and overwrites the start of the row.
    #[test]
    fn crlf_line_endings_collapse_to_lf() {
        assert_eq!(sanitize_pasted_text("abc\r\ndef\r\nghi"), "abc\ndef\nghi");
    }

    /// Regression: lone `\r` (classic Mac line ending, also produced by some
    /// macOS apps) must also become `\n` — otherwise it reaches the terminal
    /// and triggers the same column-0 jump as CRLF.
    #[test]
    fn lone_cr_becomes_newline() {
        assert_eq!(sanitize_pasted_text("foo\rbar"), "foo\nbar");
    }

    /// Tabs render as width-0 in `unicode_width` but the terminal still draws
    /// to a tab stop, so cursor math drifts. Expand to four spaces so the
    /// model and the screen agree on column positions.
    #[test]
    fn tabs_expand_so_cursor_math_matches_screen() {
        assert_eq!(sanitize_pasted_text("a\tb"), "a    b");
    }

    /// Other C0 controls (NUL, BEL, ESC) and DEL are stripped — they would
    /// either ring the bell, start a fresh escape sequence, or be rendered
    /// as a placeholder glyph that desynchronises width tracking.
    #[test]
    fn c0_controls_and_del_are_dropped() {
        let dirty = "a\x00b\x07c\x1bd\x7fe";
        assert_eq!(sanitize_pasted_text(dirty), "abcde");
    }

    /// Pure-ASCII pastes survive untouched so the common case stays cheap.
    #[test]
    fn plain_text_passes_through() {
        let s = "hello world — λ ♥ 안녕";
        assert_eq!(sanitize_pasted_text(s), s);
    }
}
