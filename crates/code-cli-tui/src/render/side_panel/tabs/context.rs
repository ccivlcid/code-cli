//! Context tab body.
//!
//! Surfaces the run profile, a per-component context-budget breakdown
//! (skipped under WRAP CLI providers — the external CLI owns the window
//! there), the graph-context payload, and session-wide metrics.

use code_cli_core::context_budget::ContextHealth;
use code_cli_core::engine::ContextUsageBreakdown;
use ratatui::style::Color;
use ratatui::text::Line;

use crate::{App, format_elapsed};

use super::super::graph_context::push_graph_context;
use super::super::i18n::ws_t;
use super::super::status::{model_display, permission_mode, provider_display};
use super::super::text::truncate_left;
use super::super::widgets::{dim_line, pair_line, pair_status_line, push_header, warning_line};

pub(in crate::render::side_panel) fn context_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::with_capacity(26);
    push_run_profile(&mut lines, app, width);
    push_context_budget(&mut lines, app, width);
    push_graph_context(&mut lines, app, width);
    push_session_metrics(&mut lines, app, width);
    lines
}

fn push_run_profile(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    push_header(lines, ws_t(app, "run_profile"));
    let provider = provider_display(app);
    lines.push(pair_line(ws_t(app, "provider"), &provider, width));
    if app.provider_mode == "cli" {
        lines.push(warning_line(ws_t(app, "limited_safety_mode"), width));
        lines.push(dim_line(ws_t(app, "cli_boundary_detail"), width));
    }
    lines.push(pair_line(ws_t(app, "model"), model_display(app), width));
    lines.push(pair_line(ws_t(app, "mode"), permission_mode(app), width));
    lines.push(pair_line(
        ws_t(app, "cwd"),
        &truncate_left(&app.cwd, width.saturating_sub(8)),
        width,
    ));
}

fn push_context_budget(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, "Context Budget");
    if app.provider_mode == "cli" {
        push_managed_cli_budget_notice(lines, app, width);
        return;
    }
    let Some(usage) = app.engine.try_context_usage_breakdown() else {
        lines.push(dim_line("context usage unavailable", width));
        return;
    };

    let health = usage.health();
    lines.push(pair_status_line(
        "status",
        &context_health_label(health),
        context_health_color(health),
        width,
    ));
    lines.push(pair_line("used", &used_context_label(&usage), width));
    lines.push(pair_line(
        "messages",
        &format_tokens(usage.message_tokens),
        width,
    ));
    lines.push(pair_line(
        "base prompt",
        &payload_item_label(usage.system_tokens, usage.system_prompt_sent),
        width,
    ));
    lines.push(pair_line(
        "tools",
        &payload_item_label(usage.tool_tokens, usage.native_tools_sent),
        width,
    ));
    lines.push(pair_line(
        "wrapper",
        &format_tokens(usage.wrapper_tokens),
        width,
    ));
    lines.push(pair_line(
        "overhead",
        &format_tokens(usage.overhead_tokens),
        width,
    ));
}

fn push_managed_cli_budget_notice(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    // For WRAP CLI providers code-cli is not the source of truth for the
    // context window — the external CLI applies its own model-native
    // limit. Showing code-cli's own structural breakdown here would be
    // misleading: a "70%" reading against code-cli's wrapper budget can
    // look alarming while the underlying CLI is at 15% of its real
    // window. Surface only what the user can act on: which model, and
    // how much room that model actually has.
    lines.push(dim_line("Managed by external CLI", width));
    lines.push(pair_line("model", model_display(app), width));
    let native_window = app.engine.provider.context_window(&app.engine.model);
    lines.push(pair_line(
        "native",
        &format_tokens(native_window as usize),
        width,
    ));
}

fn used_context_label(usage: &ContextUsageBreakdown) -> String {
    format!(
        "{} / {} ({})",
        format_tokens(usage.used_tokens()),
        format_tokens(usage.window_tokens),
        format_context_percent(usage.used_tokens(), usage.window_tokens)
    )
}

fn context_health_label(health: ContextHealth) -> String {
    match health {
        ContextHealth::Ok => format!("{} — under {}%", health.label(), 60),
        ContextHealth::Warn => format!(
            "{} — over {}%",
            health.label(),
            code_cli_core::context_budget::HEALTH_WARN_PERCENT
        ),
        ContextHealth::High => format!(
            "{} — auto-compact at {}%",
            health.label(),
            code_cli_core::context_budget::AUTO_COMPACT_PERCENT
        ),
        ContextHealth::Critical => format!(
            "{} — over {}%",
            health.label(),
            code_cli_core::context_budget::HARD_COMPACT_PERCENT
        ),
    }
}

fn context_health_color(health: ContextHealth) -> Color {
    match health {
        ContextHealth::Ok => Color::Rgb(120, 200, 120),
        ContextHealth::Warn => Color::Rgb(220, 200, 80),
        ContextHealth::High => Color::Rgb(230, 150, 60),
        ContextHealth::Critical => Color::Rgb(230, 90, 90),
    }
}

fn payload_item_label(tokens: usize, sent: bool) -> String {
    if sent {
        format_tokens(tokens)
    } else {
        "not sent in WRAP".to_string()
    }
}

fn format_context_percent(used: usize, window: usize) -> String {
    if used == 0 {
        return "0%".to_string();
    }
    let window = window.max(1);
    let raw_percent = (used as f64 / window as f64 * 100.0) as u32;
    // Do not silently clamp at 100%. After a prompt-too-long retry or in
    // sessions with conservative over-estimates, the true percentage can
    // exceed the active budget; hiding that as a flat "100%" gives the
    // user no indication that something is wrong.
    if raw_percent > 100 {
        format!(">100% ({raw_percent}%)")
    } else {
        format!("{raw_percent}%")
    }
}

fn format_tokens(tokens: usize) -> String {
    if tokens < 1000 {
        return tokens.to_string();
    }
    if tokens < 1_000_000 {
        return format!("{:.1}k", tokens as f64 / 1000.0);
    }
    format!("{:.1}m", tokens as f64 / 1_000_000.0)
}

fn push_session_metrics(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, ws_t(app, "session_metrics"));
    lines.push(pair_line(
        ws_t(app, "elapsed"),
        &format_elapsed(app.session_start.elapsed()),
        width,
    ));
    lines.push(pair_line(
        ws_t(app, "tokens"),
        &format!("{}/{}", app.total_input_tokens, app.total_output_tokens),
        width,
    ));
    if app.estimated_cost > 0.0 {
        lines.push(pair_line(
            ws_t(app, "cost"),
            &code_cli_core::cost::format_cost(app.estimated_cost),
            width,
        ));
    }
    lines.push(pair_line(
        ws_t(app, "theme"),
        if app.dark_theme {
            ws_t(app, "dark")
        } else {
            ws_t(app, "light")
        },
        width,
    ));
    lines.push(pair_line(
        ws_t(app, "queued"),
        if app.queued_message.is_some() {
            ws_t(app, "yes")
        } else {
            ws_t(app, "no")
        },
        width,
    ));
    lines.push(pair_line(
        ws_t(app, "tools_used"),
        &format_session_tool_counts(&app.session_tool_counts),
        width,
    ));
    let edits = count_edits(&app.session_tool_counts);
    if edits > 0 {
        lines.push(pair_line(
            ws_t(app, "edits_this_session"),
            &format!("{} (use /checkpoints, /undo)", edits),
            width,
        ));
    }
    if app.grep_before_graph_in_turn > 0 {
        lines.push(pair_line(
            ws_t(app, "graph_anti_pattern"),
            &format!("{}", app.grep_before_graph_in_turn),
            width,
        ));
    }
}

fn count_edits(counts: &[(String, u32)]) -> u32 {
    counts
        .iter()
        .filter(|(name, _)| name == "Edit" || name == "Write")
        .map(|(_, c)| *c)
        .sum()
}

fn format_session_tool_counts(counts: &[(String, u32)]) -> String {
    if counts.is_empty() {
        return "—".to_string();
    }
    let mut sorted: Vec<&(String, u32)> = counts.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    sorted
        .iter()
        .take(5)
        .map(|(name, count)| format!("{} {}", name, count))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_budget_labels_show_payload_boundary() {
        let usage = ContextUsageBreakdown {
            overhead_tokens: 64,
            system_tokens: 0,
            message_tokens: 420,
            tool_tokens: 0,
            wrapper_tokens: 20,
            window_tokens: 64_000,
            system_prompt_sent: false,
            native_tools_sent: false,
            total_tokens: 504,
        };

        assert_eq!(used_context_label(&usage), "504 / 64.0k (0%)");
        assert_eq!(payload_item_label(0, false), "not sent in WRAP");
        assert_eq!(payload_item_label(12_400, true), "12.4k");
    }

    #[test]
    fn context_health_label_mentions_auto_compact_threshold_at_high() {
        let label = context_health_label(ContextHealth::High);
        assert!(label.contains("HIGH"));
        assert!(
            label.contains(&code_cli_core::context_budget::AUTO_COMPACT_PERCENT.to_string()),
            "label should expose the auto-compact threshold so the user knows why HIGH was chosen: {label}"
        );
    }

    #[test]
    fn context_health_color_distinguishes_severity_buckets() {
        let ok = context_health_color(ContextHealth::Ok);
        let warn = context_health_color(ContextHealth::Warn);
        let high = context_health_color(ContextHealth::High);
        let critical = context_health_color(ContextHealth::Critical);
        assert_ne!(ok, warn);
        assert_ne!(warn, high);
        assert_ne!(high, critical);
    }

    #[test]
    fn percent_label_surfaces_over_budget_state() {
        // The previous formatter silently clamped at 100%, hiding the fact
        // that the conversation had grown past the active budget after a
        // prompt-too-long retry or a conservative over-estimate.
        assert_eq!(format_context_percent(0, 1_000), "0%");
        assert_eq!(format_context_percent(500, 1_000), "50%");
        assert_eq!(format_context_percent(1_000, 1_000), "100%");
        assert_eq!(format_context_percent(1_320, 1_000), ">100% (132%)");
    }

    #[test]
    fn context_usage_health_matches_classify_thresholds() {
        let usage = ContextUsageBreakdown {
            overhead_tokens: 0,
            system_tokens: 0,
            message_tokens: 52_000,
            tool_tokens: 0,
            wrapper_tokens: 0,
            window_tokens: 64_000,
            system_prompt_sent: true,
            native_tools_sent: true,
            total_tokens: 52_000,
        };
        // 52_000 / 64_000 = 81.25% → HIGH (auto-compact threshold).
        assert_eq!(usage.health(), ContextHealth::High);
    }
}
