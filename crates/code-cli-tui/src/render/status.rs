//! Bottom operations status bar.

use crate::{ActivityStatus, App, clr, format_elapsed};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

use super::status_quota::quota_window_status;

/// Braille-dot spinner cycle. Each frame is a single column-wide glyph so
/// the segment width stays stable regardless of the animation step. Tuned
/// to advance every other rendered frame (`SPINNER_DIVISOR`) — fast enough
/// to read as motion, slow enough not to thrash terminals that flicker on
/// every redraw.
const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_DIVISOR: u32 = 2;

pub(crate) fn render_status_bar(f: &mut Frame, app: &App, area: Rect) {
    if area.width == 0 {
        return;
    }

    // Build the status line with priority-ranked segments. When the bar is
    // narrow we drop low-priority segments (cost, session minutes, model)
    // before the high-priority ones (runtime state, context%, tokens),
    // instead of letting `fit_text` shave the rightmost characters and
    // mangle whatever happened to land at the edge.
    let text = compose_status_text(app, area.width as usize);
    let line = Line::from(Span::styled(text, status_style(app)));
    f.render_widget(Paragraph::new(line), area);
}

fn compose_status_text(app: &App, width: usize) -> String {
    // Priority 0 always renders. Higher numbers are first to be dropped
    // when the bar can't fit them all.
    let mut segments: Vec<(u8, String)> = Vec::with_capacity(7);
    segments.push((0, runtime_state(app)));
    // Turn-progress notice lives in the status bar instead of as a
    // floating overlay. Priority 0 because it is the most actionable
    // signal during an active turn (spinner == work in flight). Hidden
    // automatically when no turn notice is set, so idle screens stay
    // clean.
    if let Some(seg) = turn_notice_segment(app, width) {
        segments.push((0, seg));
    }
    segments.push((0, context_status_segment(app)));
    segments.push((1, token_usage_segment(app)));
    segments.push((2, format!("model:{}", model_badge(app))));
    if let Some(seg) = undo_pending_segment(app) {
        segments.push((2, seg));
    }
    segments.push((3, quota_window_status(app, width as u16)));
    segments.push((3, format!("session:{}", session_minutes(app))));
    if let Some(cost) = cost_segment(app) {
        segments.push((4, cost));
    }

    // Greedy fit: keep dropping the lowest-priority remaining segment until
    // the join fits. Stable so the visual order stays consistent.
    let separator = " | ";
    let sep_w = UnicodeWidthStr::width(separator);
    let mut indices: Vec<usize> = (0..segments.len()).collect();
    loop {
        let total: usize = indices
            .iter()
            .map(|&i| UnicodeWidthStr::width(segments[i].1.as_str()))
            .sum::<usize>()
            + sep_w * indices.len().saturating_sub(1);
        if total <= width {
            break;
        }
        // Find lowest-priority entry, scanning right-to-left so we drop
        // tail items first when priorities tie.
        let drop_pos = indices
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|&(_, &i)| segments[i].0)
            .map(|(pos, _)| pos);
        match drop_pos {
            Some(pos) if segments[indices[pos]].0 > 0 => {
                indices.remove(pos);
            }
            _ => break, // only priority-0 segments remain
        }
    }

    let joined = indices
        .iter()
        .map(|&i| segments[i].1.as_str())
        .collect::<Vec<_>>()
        .join(separator);
    fit_text(&joined, width)
}

fn model_badge(app: &App) -> String {
    let model = if app.engine.model.is_empty() {
        "default"
    } else {
        app.engine.model.as_str()
    };
    format!("{}:{}", provider_badge(app), model)
}

fn provider_badge(app: &App) -> &'static str {
    match (app.provider_name.as_str(), app.provider_mode.as_str()) {
        ("openai", "cli") => "openai/codex",
        ("openai", _) => "openai/api",
        ("gemini", "cli") => "gemini/cli",
        ("anthropic", "cli") => "claude/cli",
        ("anthropic", _) => "anthropic/api",
        ("cursor", _) => "cursor",
        ("custom", _) => "custom",
        _ => "provider",
    }
}

fn turn_notice_segment(app: &App, width: usize) -> Option<String> {
    let notice = app.turn_notice.as_ref()?;
    let icon = match notice.status {
        ActivityStatus::Running => spinner_frame(app.frame),
        ActivityStatus::Success => "✓",
        ActivityStatus::Error => "!",
        ActivityStatus::Interrupted => "⊘",
        ActivityStatus::Info => "ℹ",
    };
    let elapsed = app
        .turn_start
        .filter(|_| app.is_streaming && matches!(notice.status, ActivityStatus::Running))
        .map(|started| format!(" {}", format_elapsed(started.elapsed())))
        .unwrap_or_default();
    let title = if notice.title.is_empty() {
        notice_label(notice.status)
    } else {
        notice.title.as_str()
    };
    let mut segment = format!("{icon} {title}");
    if width >= 96 && !notice.detail.trim().is_empty() {
        segment.push_str(": ");
        segment.push_str(notice.detail.trim());
    }
    segment.push_str(&elapsed);
    Some(segment)
}

fn spinner_frame(frame: u32) -> &'static str {
    let index = ((frame / SPINNER_DIVISOR) as usize) % SPINNER_FRAMES.len();
    SPINNER_FRAMES[index]
}

fn notice_label(status: ActivityStatus) -> &'static str {
    match status {
        ActivityStatus::Running => "Working",
        ActivityStatus::Success => "Done",
        ActivityStatus::Error => "Needs attention",
        ActivityStatus::Interrupted => "Stopped",
        ActivityStatus::Info => "Info",
    }
}

fn runtime_state(app: &App) -> String {
    if let Some(tool) = &app.active_tool {
        return format!("tool:{}", tool);
    }
    if !app.bg_tasks.general_label.is_empty() {
        return app
            .bg_tasks
            .general_label
            .trim_end_matches('.')
            .to_ascii_lowercase();
    }
    if app.is_streaming {
        return "thinking".to_string();
    }
    operation_mode(app).to_string()
}

fn operation_mode(app: &App) -> &'static str {
    let mode = app
        .engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode)
        .unwrap_or(code_cli_tools::PermissionMode::Default);
    match mode {
        code_cli_tools::PermissionMode::Bypass => "trust-all",
        code_cli_tools::PermissionMode::AcceptEdits => "edits-ok",
        code_cli_tools::PermissionMode::Plan => "plan",
        code_cli_tools::PermissionMode::Default => "manual",
    }
}

fn session_minutes(app: &App) -> String {
    format!("{}m", app.session_start.elapsed().as_secs() / 60)
}

fn context_status_segment(app: &App) -> String {
    app.engine
        .try_context_usage_breakdown()
        .map(|usage| {
            format_context_status_segment(
                usage.used_tokens(),
                usage.window_tokens,
                usage.message_tokens,
            )
        })
        .unwrap_or_else(|| "ctx:? msg:?".to_string())
}

fn format_context_status_segment(used: usize, window: usize, message_tokens: usize) -> String {
    format!(
        "ctx:{} msg:{}",
        format_context_percent(used, window),
        format_token_total(message_tokens as u64)
    )
}

fn format_context_percent(used: usize, window: usize) -> String {
    if used == 0 {
        return "0%".to_string();
    }
    let window = window.max(1);
    format!(
        "{}%",
        (used as f64 / window as f64 * 100.0).min(100.0) as u32
    )
}

fn token_usage_segment(app: &App) -> String {
    let total = app.total_input_tokens + app.total_output_tokens;
    format_token_usage_segment(total, app.usage_windows)
}

fn format_token_usage_segment(total: u64, windows: crate::UsageWindowTotals) -> String {
    let session = format_token_total(total);
    if !windows.has_usage() {
        return format!("usage:{session}");
    }
    format!(
        "usage:{session} 5h:{} wk:{}",
        format_token_total(windows.five_hour_tokens),
        format_token_total(windows.week_tokens)
    )
}

fn format_token_total(tokens: u64) -> String {
    if tokens < 1000 {
        return tokens.to_string();
    }
    if tokens < 1_000_000 {
        return format!("{:.1}k", tokens as f64 / 1000.0);
    }
    format!("{:.1}m", tokens as f64 / 1_000_000.0)
}

/// Build the cost segment for the status bar. Returns `None` when no tokens
/// have been consumed yet, or when the active model has no known pricing
/// (e.g. custom providers); in either case we omit the segment entirely rather
/// than render `$0.00`.
fn cost_segment(app: &App) -> Option<String> {
    if app.total_input_tokens == 0 && app.total_output_tokens == 0 {
        return None;
    }
    if app.estimated_cost <= 0.0 {
        return None;
    }
    if app.estimated_cost < 0.01 {
        return Some("<$0.01".to_string());
    }
    Some(code_cli_core::cost::format_cost(app.estimated_cost))
}

/// Status-bar segment showing the number of edits currently revertable via
/// `/undo`. Hidden entirely when the journal is empty so the bar stays
/// clean on idle / read-only screens.
fn undo_pending_segment(app: &App) -> Option<String> {
    format_undo_pending_segment(app.undo_pending_count)
}

fn format_undo_pending_segment(count: u32) -> Option<String> {
    if count == 0 {
        return None;
    }
    Some(format!("undo:{count}"))
}

fn status_style(app: &App) -> Style {
    if app.workspace.last_error.is_some() {
        // `clr().error` adapts to dark/light theme — the previous hardcoded
        // pink had ~3:1 contrast against a white terminal background.
        return Style::default()
            .fg(clr().error)
            .add_modifier(Modifier::BOLD);
    }
    if app.is_streaming || app.active_tool.is_some() || app.bg_tasks.general_rx.is_some() {
        return Style::default().fg(clr().accent);
    }
    Style::default().fg(clr().dim)
}

fn fit_text(text: &str, width: usize) -> String {
    if UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    if width <= 1 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 1;
    for ch in text.chars() {
        let ch_width = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > width {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_text_respects_cjk_display_width() {
        assert!(UnicodeWidthStr::width(fit_text("검증 결과 확인", 7).as_str()) <= 7);
    }

    #[test]
    fn context_percent_formats_retained_context_ratio() {
        assert_eq!(format_context_percent(0, 1000), "0%");
        assert_eq!(format_context_percent(250, 1000), "25%");
        assert_eq!(format_context_percent(1500, 1000), "100%");
    }

    #[test]
    fn context_status_segment_shows_percent_and_message_tokens() {
        assert_eq!(
            format_context_status_segment(12_800, 64_000, 420),
            "ctx:20% msg:420"
        );
        assert_eq!(
            format_context_status_segment(12_800, 64_000, 12_400),
            "ctx:20% msg:12.4k"
        );
    }

    #[test]
    fn format_token_total_labels_units() {
        assert_eq!(format_token_total(0), "0");
        assert_eq!(format_token_total(999), "999");
        assert_eq!(format_token_total(155_000), "155.0k");
        assert_eq!(format_token_total(1_250_000), "1.2m");
    }

    #[test]
    fn undo_pending_segment_hidden_when_zero() {
        assert_eq!(format_undo_pending_segment(0), None);
    }

    #[test]
    fn undo_pending_segment_renders_count_when_positive() {
        assert_eq!(format_undo_pending_segment(1).as_deref(), Some("undo:1"));
        assert_eq!(format_undo_pending_segment(42).as_deref(), Some("undo:42"));
    }

    #[test]
    fn token_usage_segment_includes_rolling_windows_when_available() {
        let segment = format_token_usage_segment(
            31_500,
            crate::UsageWindowTotals {
                five_hour_tokens: 31_500,
                week_tokens: 155_000,
            },
        );

        assert_eq!(segment, "usage:31.5k 5h:31.5k wk:155.0k");
    }

    /// Reproduce the priority-fit logic in isolation so we can verify the
    /// drop order without standing up a full `App`.
    fn fit_segments(segments: &[(u8, &str)], width: usize) -> String {
        let separator = " | ";
        let sep_w = UnicodeWidthStr::width(separator);
        let mut indices: Vec<usize> = (0..segments.len()).collect();
        loop {
            let total: usize = indices
                .iter()
                .map(|&i| UnicodeWidthStr::width(segments[i].1))
                .sum::<usize>()
                + sep_w * indices.len().saturating_sub(1);
            if total <= width {
                break;
            }
            let drop_pos = indices
                .iter()
                .enumerate()
                .rev()
                .max_by_key(|&(_, &i)| segments[i].0)
                .map(|(pos, _)| pos);
            match drop_pos {
                Some(pos) if segments[indices[pos]].0 > 0 => {
                    indices.remove(pos);
                }
                _ => break,
            }
        }
        indices
            .iter()
            .map(|&i| segments[i].1)
            .collect::<Vec<_>>()
            .join(separator)
    }

    #[test]
    fn priority_fit_drops_low_priority_first() {
        let segs = &[
            (0u8, "core"),   // priority 0 — must stay
            (3u8, "extra"),  // priority 3 — drop first
            (1u8, "tokens"), // priority 1
        ];
        // Wide enough for everything.
        let all = fit_segments(segs, 80);
        assert!(all.contains("extra") && all.contains("core") && all.contains("tokens"));

        // Narrow → drop priority 3 first.
        let narrow = fit_segments(segs, 14);
        assert!(narrow.contains("core") && narrow.contains("tokens"));
        assert!(!narrow.contains("extra"));

        // Very narrow → keep only priority 0.
        let very_narrow = fit_segments(segs, 4);
        assert_eq!(very_narrow, "core");
    }
}
