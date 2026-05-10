//! Streaming-only rendering: live cursor, tool progress, lightweight markdown.
//!
//! Used while a turn is in flight. Re-rendered every animation tick, so it
//! avoids syntect highlighting and the full markdown pass.

use crate::{
    ActivityStatus, App, SYM_BULLET, clr, format_elapsed,
    tools_display::{parse_file_change_line, parse_tool_start_line},
};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Per-call state for `render_streaming_content`. Held on `App` so that a
/// stable-prefix flush mid-code-block carries `in_code_block` (and friends)
/// into the next suffix render - otherwise the renderer "wakes up" outside
/// the fence and treats subsequent code lines as plain text.
#[derive(Default, Clone)]
pub(crate) struct StreamRenderState {
    pub in_code_block: bool,
    pub code_line_num: u32,
    pub first_text_rendered: bool,
    pub prev_was_tool: bool,
}

/// First-line treatment for an assistant response.
/// Used both by the cache (post-completion) and the streaming renderer
/// so the line doesn't visually jump on stream?뭖omplete transition.
pub(super) fn assistant_first_line(text: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            "  code-cli",
            Style::default()
                .fg(clr().assistant)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(text.to_string(), Style::default().fg(clr().text)),
    ])
}

/// Slice the unstable suffix off `content` past the stable prefix length.
///
/// Tolerates two edge conditions instead of panicking:
/// 1. `stable_len > content.len()` — happens when a turn restart truncates
///    `streaming_cache.response` before the renderer observes the reset.
/// 2. `stable_len` lands inside a multi-byte UTF-8 sequence — possible if a
///    text-delta arrives mid-codepoint and an early flush captures the
///    leading byte. `str::get` returns `None` in that case; we yield `""`
///    so the next frame can recover once the boundary becomes valid.
fn streaming_suffix(content: &str, stable_len: usize) -> &str {
    content.get(stable_len..).unwrap_or("")
}

/// Build the live streaming "tail": the unstable suffix rendered on top of
/// `app.streaming_cache.render_state` plus the tool-progress / cursor indicator.
///
/// The stable prefix is **not** included here. It already lives in
/// `app.streaming_cache.stable_lines` and the caller (`render_messages`) reads
/// from that slice directly so we don't clone every cached line each frame.
pub(super) fn build_streaming_tail(app: &App, lines: &mut Vec<Line<'static>>) {
    let shimmer_color = if (app.frame / 8).is_multiple_of(2) {
        Color::Rgb(185, 185, 185)
    } else {
        Color::Rgb(153, 153, 153)
    };
    if app.streaming_cache.response.trim().is_empty() {
        lines.push(Line::from(""));
        let secs = app.turn_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let status = if app.current_thinking.is_empty() {
            "Waiting for first response..."
        } else {
            "Reasoning before the next visible step..."
        };
        let mut spans = vec![
            Span::styled(
                format!("  {} ", SYM_BULLET),
                Style::default().fg(shimmer_color),
            ),
            Span::styled(status, Style::default().fg(clr().dim)),
        ];
        if secs >= 2 {
            spans.push(Span::styled(
                format!("  {}s", secs),
                Style::default().fg(clr().dim),
            ));
        }
        lines.push(Line::from(spans));

        let detail = waiting_response_detail(
            &app.provider_name,
            &app.engine.model,
            secs,
            app.current_thinking.is_empty(),
            app.active_tool.is_none(),
            app.stream_usage.is_none(),
        );
        lines.push(Line::from(Span::styled(
            format!("    {detail}"),
            Style::default()
                .fg(clr().dim)
                .add_modifier(Modifier::ITALIC),
        )));
        return;
    }
    let suffix = streaming_suffix(
        &app.streaming_cache.response,
        app.streaming_cache.stable_len,
    );
    if !suffix.is_empty() {
        // Clone the persistent state so per-frame suffix work doesn't pollute
        // it; text_delta.rs owns transitions when committing new stable lines.
        let mut tmp = app.streaming_cache.render_state.clone();
        render_streaming_content(&mut tmp, suffix, lines);
    }
    if app.active_tool.is_some() {
        let summary = live_work_summary(app);
        let elapsed_str = app
            .tool_start_time
            .map(|t| format!(" {}", format_elapsed(t.elapsed())))
            .unwrap_or_default();
        let response_rate = live_response_rate(app)
            .map(|rate| format!(" | {rate}"))
            .unwrap_or_default();
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {} ", SYM_BULLET),
                Style::default().fg(shimmer_color),
            ),
            Span::styled(
                format!("{}\u{2026}", summary),
                Style::default().fg(clr().dim),
            ),
            Span::styled(elapsed_str, Style::default().fg(clr().dim)),
            Span::styled(response_rate, Style::default().fg(clr().dim)),
        ]));
    } else {
        let cursor_color = match (app.frame / 4) % 3 {
            // First two stops are the brand orange gradient (intentionally
            // theme-agnostic so the cursor reads the same in both themes);
            // the trailing fade defers to `clr().dim` so it stays visible
            // against a light terminal background instead of vanishing.
            0 => Color::Rgb(215, 119, 87),
            1 => Color::Rgb(245, 149, 117),
            _ => clr().dim,
        };
        let mut spans = vec![Span::styled(
            "  \u{2588}",
            Style::default().fg(cursor_color),
        )];
        if let Some(rate) = live_response_rate(app) {
            spans.push(Span::styled(
                format!("  {rate}"),
                Style::default().fg(clr().dim),
            ));
        }
        lines.push(Line::from(spans));
    }
}

fn waiting_response_detail(
    provider: &str,
    model: &str,
    elapsed_secs: u64,
    no_thinking: bool,
    no_active_tool: bool,
    no_usage: bool,
) -> String {
    // Surface the provider/model + elapsed counter as soon as we cross
    // 2s of dead air. Earlier feedback than the previous 5s threshold:
    // users on slow networks were left staring at the generic message
    // long enough to suspect the app was hung.
    if elapsed_secs >= 2 && no_thinking && no_active_tool && no_usage {
        return format!("{provider}/{model} | waiting {elapsed_secs}s | no stream events yet");
    }
    "No file or command action has started yet".to_string()
}

fn live_response_rate(app: &App) -> Option<String> {
    let elapsed = app.turn_start?.elapsed();
    let visible_chars = app.streaming_cache.response.trim_end().chars().count();
    format_live_response_rate(
        elapsed,
        app.stream_usage.as_ref().map(|usage| usage.output_tokens),
        visible_chars,
    )
}

fn format_live_response_rate(
    elapsed: std::time::Duration,
    usage_output_tokens: Option<u32>,
    visible_chars: usize,
) -> Option<String> {
    if elapsed.as_secs() == 0 {
        return None;
    }
    if let Some(output_tokens) = usage_output_tokens
        && output_tokens > 0
    {
        let tokens_per_second = f64::from(output_tokens) / elapsed.as_secs_f64();
        return Some(format!(
            "{} | {tokens_per_second:.1} tok/s",
            format_elapsed(elapsed)
        ));
    }
    if visible_chars == 0 {
        return None;
    }
    let approx_tokens = (visible_chars as f64 / 4.0).max(1.0);
    let tokens_per_second = approx_tokens / elapsed.as_secs_f64();
    Some(format!(
        "{} | ~{tokens_per_second:.1} tok/s",
        format_elapsed(elapsed)
    ))
}

fn live_work_summary(app: &App) -> String {
    if let Some(file) = app
        .workspace
        .file_activity
        .iter()
        .rev()
        .find(|file| file.last_status == ActivityStatus::Running)
    {
        return format!("{} {}", file.action.label().to_lowercase(), file.path);
    }
    format_live_tool_summary(&app.turn_tool_counts)
}

/// Format a live tool summary in present tense (original style).
/// e.g., "Searching for 1 pattern, reading 1 file, running 2 bash commands"
fn format_live_tool_summary(counts: &[(String, u32)]) -> String {
    const LABELS: &[(&str, &str, &str, &str)] = &[
        ("Grep", "Searching for", "pattern", "patterns"),
        ("Read", "reading", "file", "files"),
        ("Write", "writing", "file", "files"),
        ("Edit", "editing", "file", "files"),
        ("Bash", "running", "bash command", "bash commands"),
        ("Glob", "globbing", "pattern", "patterns"),
        ("WebFetch", "fetching", "URL", "URLs"),
        ("WebSearch", "searching", "query", "queries"),
    ];
    if counts.is_empty() {
        return "Working".to_string();
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|(name, count)| {
            if let Some((_, verb, sg, pl)) = LABELS.iter().find(|(n, ..)| *n == name) {
                format!("{} {} {}", verb, count, if *count == 1 { sg } else { pl })
            } else {
                format!("using {}", name)
            }
        })
        .collect();
    parts.join(", ")
}

/// Lightweight streaming renderer: skip full markdown parsing and syntect highlighting.
/// Supports basic formatting: code blocks (```), inline code (`), bold (**), tool indicators.
///
/// `state` carries continuity across calls so a stable-prefix flush ending mid-code-block
/// resumes correctly when the next suffix is rendered.
pub(crate) fn render_streaming_content(
    state: &mut StreamRenderState,
    content: &str,
    lines: &mut Vec<Line<'static>>,
) {
    let code_bg = Color::Rgb(40, 40, 40);
    // Border/line-number colors must keep contrast >= 4.5:1 against `code_bg`
    // for legibility — the previous Rgb(100/80, ..) values were ~2:1 and
    // looked like a dim smudge on most terminals.
    let code_border = Style::default().fg(Color::Rgb(160, 160, 160)).bg(code_bg);
    let code_text = Style::default().fg(Color::Rgb(220, 220, 220)).bg(code_bg);
    let line_num_style = Style::default().fg(Color::Rgb(140, 140, 140)).bg(code_bg);

    let all_lines: Vec<&str> = content.lines().collect();

    for (idx, line) in all_lines.iter().enumerate() {
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            state.prev_was_tool = false;
            if state.in_code_block {
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        "\u{2514}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}",
                        code_border,
                    ),
                ]));
                state.in_code_block = false;
                state.code_line_num = 0;
            } else {
                let lang = trimmed.trim_start_matches('`').trim();
                let label = if lang.is_empty() { "code" } else { lang };
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(format!("\u{250C}\u{2500} {} \u{2500}", label), code_border),
                ]));
                state.in_code_block = true;
            }
            continue;
        }

        if state.in_code_block {
            state.code_line_num += 1;
            // Match cache layout: 2-space indent (added by flush_md) + line nums.
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(format!(" {:3} ", state.code_line_num), line_num_style),
                Span::styled(format!("\u{2502} {}", line), code_text),
            ]));
            continue;
        }

        if trimmed.starts_with("[tool-summary]") {
            state.prev_was_tool = false;
            let text = trimmed.strip_prefix("[tool-summary]").unwrap_or(trimmed);
            lines.push(Line::from(Span::styled(
                format!("  {}", text),
                Style::default().fg(clr().dim).bg(Color::Rgb(44, 50, 62)),
            )));
        } else if trimmed.starts_with("[file-change]") {
            state.prev_was_tool = false;
            let text = parse_file_change_line(trimmed)
                .map(|change| change.text)
                .unwrap_or(trimmed);
            lines.push(Line::from(Span::styled(
                format!("  {}", text),
                Style::default()
                    .fg(Color::Rgb(210, 230, 210))
                    .bg(Color::Rgb(28, 58, 42))
                    .add_modifier(Modifier::BOLD),
            )));
        } else if trimmed.starts_with("[file-preview]") {
            state.prev_was_tool = false;
            let text = trimmed.strip_prefix("[file-preview]").unwrap_or(trimmed);
            let is_add = text.trim_start().starts_with('+');
            // Foreground/background pairs picked so each diff line clears
            // WCAG AA (>= 4.5:1) for normal text against the row background.
            // Verified ratios:
            //   add: RGB(94,190,118) on RGB(24,55,34)  ≈ 5.46:1
            //   del: RGB(235,140,155) on RGB(72,36,42) ≈ 5.61:1
            // The previous red foreground was 4.21:1 (borderline AA fail).
            let (fg, bg) = if is_add {
                (Color::Rgb(94, 190, 118), Color::Rgb(24, 55, 34))
            } else {
                (Color::Rgb(235, 140, 155), Color::Rgb(72, 36, 42))
            };
            lines.push(Line::from(Span::styled(
                format!("  {}", text),
                Style::default().fg(fg).bg(bg),
            )));
        } else if let Some(tool_start) = parse_tool_start_line(trimmed) {
            if !state.prev_was_tool {
                state.first_text_rendered = true;
            }
            state.prev_was_tool = true;
            let tool_text = tool_start.text;
            let next_line = all_lines.get(idx + 1).map(|l| l.trim());
            let has_result =
                next_line.is_some_and(|l| l.starts_with('\u{23BF}') || l.starts_with('\u{2514}'));
            // Whole-word match so "no error", "error_count == 0",
            // "error: false", or filenames like "errors.log" don't paint a
            // success result red. We split on ASCII non-alphanumerics and
            // compare each token case-insensitively against "error".
            let is_error = has_result
                && next_line.is_some_and(|l| {
                    l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .any(|tok| tok.eq_ignore_ascii_case("error"))
                });
            let bullet_color = if !has_result {
                clr().dim
            } else if is_error {
                clr().error
            } else {
                clr().success
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {} ", SYM_BULLET),
                    Style::default().fg(bullet_color),
                ),
                Span::styled(
                    tool_text.to_string(),
                    Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
                ),
            ]));
        } else if trimmed.starts_with('\u{23BF}') || trimmed.starts_with('\u{2514}') {
            state.prev_was_tool = true;
            let result_text = trimmed
                .trim_start_matches('\u{23BF}')
                .trim_start_matches('\u{2514}')
                .trim();
            lines.push(Line::from(Span::styled(
                format!("    \u{23BF}  {}", result_text),
                Style::default().fg(clr().dim),
            )));
        } else if trimmed == "[done]" || trimmed == "[error]" {
            continue;
        } else if trimmed.starts_with('\u{26A0}') {
            state.prev_was_tool = false;
            lines.push(Line::from(Span::styled(
                format!("  {}", line),
                Style::default().fg(Color::Rgb(150, 108, 30)),
            )));
        } else if trimmed.is_empty() {
            if !state.prev_was_tool {
                lines.push(Line::from(""));
            }
        } else {
            state.prev_was_tool = false;
            if !state.first_text_rendered {
                state.first_text_rendered = true;
                lines.push(assistant_first_line(line));
            } else {
                let spans = parse_inline_formatting(line);
                let mut indented: Vec<Span<'static>> = vec![Span::raw("  ")];
                indented.extend(spans);
                lines.push(Line::from(indented));
            }
        }
    }
}

/// Parse inline formatting: `code` and **bold**
fn parse_inline_formatting(text: &str) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut chars = text.chars().peekable();
    let mut buf = String::new();

    let code_style = Style::default()
        .fg(Color::Rgb(230, 180, 80))
        .bg(Color::Rgb(50, 50, 50));
    let bold_style = Style::default().fg(clr().text).add_modifier(Modifier::BOLD);

    while let Some(c) = chars.next() {
        if c == '`' {
            if !buf.is_empty() {
                spans.push(Span::styled(
                    std::mem::take(&mut buf),
                    Style::default().fg(clr().text),
                ));
            }
            let mut code = String::new();
            for ch in chars.by_ref() {
                if ch == '`' {
                    break;
                }
                code.push(ch);
            }
            if !code.is_empty() {
                spans.push(Span::styled(format!("`{}`", code), code_style));
            }
        } else if c == '*' && chars.peek() == Some(&'*') {
            chars.next();
            if !buf.is_empty() {
                spans.push(Span::styled(
                    std::mem::take(&mut buf),
                    Style::default().fg(clr().text),
                ));
            }
            let mut bold = String::new();
            loop {
                match chars.next() {
                    Some('*') if chars.peek() == Some(&'*') => {
                        chars.next();
                        break;
                    }
                    Some(ch) => bold.push(ch),
                    None => break,
                }
            }
            if !bold.is_empty() {
                spans.push(Span::styled(bold, bold_style));
            }
        } else {
            buf.push(c);
        }
    }
    if !buf.is_empty() {
        spans.push(Span::styled(buf, Style::default().fg(clr().text)));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn live_response_rate_prefers_provider_usage_tokens() {
        let rate =
            format_live_response_rate(Duration::from_secs(2), Some(20), 400).expect("live rate");

        assert_eq!(rate, "2.0s | 10.0 tok/s");
    }

    #[test]
    fn live_response_rate_falls_back_to_character_estimate() {
        let rate = format_live_response_rate(Duration::from_secs(2), None, 80).expect("live rate");

        assert_eq!(rate, "2.0s | ~10.0 tok/s");
    }

    #[test]
    fn waiting_response_detail_names_slow_provider_and_model() {
        let detail = waiting_response_detail("openai", "gpt-test", 7, true, true, true);

        assert_eq!(
            detail,
            "openai/gpt-test | waiting 7s | no stream events yet"
        );
    }

    #[test]
    fn waiting_response_detail_stays_generic_before_threshold() {
        let detail = waiting_response_detail("openai", "gpt-test", 1, true, true, true);

        assert_eq!(detail, "No file or command action has started yet");
    }

    #[test]
    fn waiting_response_detail_surfaces_provider_at_two_seconds() {
        let detail = waiting_response_detail("anthropic", "claude-test", 2, true, true, true);

        assert_eq!(
            detail,
            "anthropic/claude-test | waiting 2s | no stream events yet"
        );
    }

    #[test]
    fn streaming_suffix_returns_tail_after_stable_prefix() {
        assert_eq!(streaming_suffix("hello world", 6), "world");
        assert_eq!(streaming_suffix("hello", 5), "");
    }

    #[test]
    fn streaming_suffix_tolerates_stale_stable_len_after_turn_reset() {
        // turn_complete / disconnect / cancel paths reset
        // `streaming_cache.response` to "" but until the next render
        // `streaming_cache.stable_len` may briefly point past the new content.
        // The renderer must yield an empty suffix instead of panicking.
        assert_eq!(streaming_suffix("", 999), "");
        assert_eq!(streaming_suffix("short", 9000), "");
    }

    #[test]
    fn streaming_suffix_tolerates_non_char_boundary() {
        // `안` is 3 bytes in UTF-8. A flush landing at byte offset 1 or 2
        // is in the middle of the codepoint; `str::get` returns None and we
        // yield "" so the frame after the next text_delta can resync.
        let content = "안녕";
        assert_eq!(streaming_suffix(content, 1), "");
        assert_eq!(streaming_suffix(content, 2), "");
        assert_eq!(streaming_suffix(content, 3), "녕");
    }
}
