//! Permission prompt modal.
//!
//! Renders the per-tool permission dialog the engine surfaces before
//! mutating ops. Tool-specific payloads (Edit/Write diffs) get a
//! structured preview via [`super::super::overlay_diff`]; everything else
//! falls back to a wrapped text summary capped at 12 visible rows.

use crate::{App, PendingPermission, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use super::super::overlay_shared::{centered_rect, fit_line};
use super::shared::{render_tiny_overlay_hint, wrap_plain_line};

pub(crate) fn render_permission_prompt(f: &mut Frame, app: &App, messages_area: Rect) {
    let perm = match &app.pending_permission {
        Some(p) => p,
        None => return,
    };
    if messages_area.width < 20 || messages_area.height < 6 {
        render_tiny_overlay_hint(f, messages_area, "Resize terminal for permission prompt");
        return;
    }
    let prompt_width = 80u16.min(messages_area.width.saturating_sub(4));
    // Diff previews can be tall; let the overlay grow up to the available
    // height when the payload is a structured diff. Other tools keep the
    // compact 16-row dialog so they don't crowd the chat surface.
    let payload_is_diff = !perm.payload.is_none();
    let max_height = if payload_is_diff {
        36
    } else if is_wrap_mode_permission(perm) {
        20
    } else {
        16
    };
    let prompt_height = messages_area
        .height
        .min(max_height)
        .max(messages_area.height.min(8));
    let prompt_area = centered_rect(messages_area, prompt_width, prompt_height);
    f.render_widget(Clear, prompt_area);

    let bg = Color::Rgb(25, 25, 35);
    let mut lines = build_perm_content(perm, prompt_width, bg);
    build_perm_options(perm, bg, &mut lines);
    lines.push(Line::from(Span::styled(
        " Esc to deny \u{00B7} Enter to confirm \u{00B7} 1/2/3 or y/a/n",
        // Was Rgb(80,80,80) — ~2:1 against the bg(25,25,35) panel and easy
        // to miss. Bumped so the keyboard hint passes a 4.5:1 contrast bar.
        Style::default().fg(Color::Rgb(180, 180, 180)).bg(bg),
    )));

    let title = format!(" {} ", perm.tool_name);
    let perm_color = Color::Rgb(177, 185, 249);
    let block = Block::default()
        .borders(Borders::TOP)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(perm_color).bg(bg))
        .title(Span::styled(
            title,
            Style::default().fg(perm_color).add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .style(Style::default().bg(bg)),
        prompt_area,
    );
}

/// Build permission dialog content: command code block + warnings + "Do you want to proceed?"
fn build_perm_content(perm: &PendingPermission, width: u16, bg: Color) -> Vec<Line<'static>> {
    let code_bg = Color::Rgb(35, 35, 45);
    let max_w = (width as usize).saturating_sub(4);
    let mut lines = vec![Line::from("")];

    // For Edit/Write tools we render a structured diff preview. For all
    // others (Bash, Grep, Read, etc.) the legacy text-summary path is used.
    use code_cli_tools::PermissionPayload;
    let mut used_payload = false;
    match &perm.payload {
        PermissionPayload::EditDiff {
            file_path,
            old,
            new,
        } => {
            used_payload = true;
            for line in
                super::super::overlay_diff::render_edit_diff(file_path, old, new, width, code_bg)
            {
                lines.push(line);
            }
        }
        PermissionPayload::WriteFile {
            file_path,
            contents,
            previous_contents,
            is_overwrite,
        } => {
            used_payload = true;
            for line in super::super::overlay_diff::render_write_diff(
                file_path,
                contents,
                previous_contents,
                *is_overwrite,
                width,
                code_bg,
            ) {
                lines.push(line);
            }
        }
        PermissionPayload::None => {}
    }

    if !used_payload {
        // Cap at 12 visible lines so long Bash payloads (multi-line scripts,
        // pasted shell snippets) stay scannable without nuking the chat
        // surface; surface a "(N more lines)" hint when we drop the rest so
        // the operator knows they aren't seeing the full command.
        const MAX_PERM_LINES: usize = 12;
        let mut rendered_lines = 0usize;
        let mut hidden_source_lines = 0usize;
        for line in perm.input_summary.lines() {
            if rendered_lines >= MAX_PERM_LINES {
                hidden_source_lines += 1;
                continue;
            }
            let style = if line.starts_with("- ") {
                Style::default().fg(clr().error).bg(code_bg)
            } else if line.starts_with("+ ") {
                Style::default().fg(clr().success).bg(code_bg)
            } else {
                Style::default().fg(Color::White).bg(code_bg)
            };
            for wrapped in wrap_plain_line(line, max_w) {
                if rendered_lines >= MAX_PERM_LINES {
                    hidden_source_lines += 1;
                    break;
                }
                lines.push(Line::from(Span::styled(format!("  {}", wrapped), style)));
                rendered_lines += 1;
            }
        }
        if hidden_source_lines > 0 {
            lines.push(Line::from(Span::styled(
                format!("  \u{2026} ({hidden_source_lines} more lines hidden)"),
                Style::default().fg(clr().dim).bg(code_bg),
            )));
        }
    }
    if let Some(pos) = perm.description.find('\n') {
        let desc = fit_line(perm.description[pos + 1..].trim(), max_w);
        if !desc.trim().is_empty() {
            lines.push(Line::from(Span::styled(
                format!("  {}", desc),
                Style::default().fg(clr().dim).bg(bg),
            )));
        }
    }
    if !used_payload && (perm.input_summary.contains("$(") || perm.input_summary.contains('`')) {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            " Contains command_substitution",
            Style::default().fg(clr().system).bg(bg),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        permission_question(perm),
        Style::default().fg(Color::White).bg(bg),
    )));
    lines
}

fn build_perm_options(perm: &PendingPermission, bg: Color, lines: &mut Vec<Line<'static>>) {
    let options = permission_options(perm);
    for (i, opt) in options.iter().enumerate() {
        let marker = if i == perm.selected { "\u{276F}" } else { " " };
        let style = if i == perm.selected {
            Style::default()
                .fg(clr().success)
                .bg(bg)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White).bg(bg)
        };
        lines.push(Line::from(Span::styled(
            format!(" {} {}. {}", marker, i + 1, opt),
            style,
        )));
    }
}

fn permission_question(perm: &PendingPermission) -> &'static str {
    if is_wrap_mode_permission(perm) {
        " Start external CLI?"
    } else {
        " Do you want to proceed?"
    }
}

fn permission_options(perm: &PendingPermission) -> [&'static str; 3] {
    if is_wrap_mode_permission(perm) {
        [
            "Allow this turn",
            "Always allow this session",
            "Do not start",
        ]
    } else if perm.input_summary.contains("3. Continue read-only") {
        ["Allow", "Always allow", "Continue read-only"]
    } else {
        ["Yes", "Always", "No"]
    }
}

fn is_wrap_mode_permission(perm: &PendingPermission) -> bool {
    perm.tool_name == "Managed CLI edits" || perm.input_summary.contains("Runtime: WRAP mode")
}

#[cfg(test)]
mod tests {
    use super::*;
    use code_cli_tools::{PermissionAnswer, PermissionPayload};

    fn pending_permission(input_summary: &str, selected: usize) -> PendingPermission {
        let (response_tx, _response_rx) = tokio::sync::oneshot::channel::<PermissionAnswer>();
        PendingPermission {
            tool_name: "Managed CLI edits".to_string(),
            description: "Allow WRAP mode external CLI to run this turn?".to_string(),
            input_summary: input_summary.to_string(),
            payload: PermissionPayload::None,
            response_tx,
            selected,
        }
    }

    fn lines_text(lines: &[Line<'static>]) -> String {
        lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn wrap_mode_permission_uses_selectable_specific_options() {
        let perm = pending_permission(
            "Provider: gemini\nRuntime: WRAP mode\nWorking directory: C:\\repo",
            0,
        );
        let bg = Color::Rgb(25, 25, 35);
        let mut lines = build_perm_content(&perm, 80, bg);
        build_perm_options(&perm, bg, &mut lines);

        let text = lines_text(&lines);

        assert!(text.contains("Start external CLI?"));
        assert!(text.contains("1. Allow this turn"));
        assert!(text.contains("2. Always allow this session"));
        assert!(text.contains("3. Do not start"));
        assert!(!text.contains("1. Yes"));
    }

    #[test]
    fn permission_summary_wraps_instead_of_truncating_long_lines() {
        let perm = pending_permission(
            "Provider: gemini\nRuntime: WRAP mode\nExternal CLI owns internal tools; native per-tool permissions wrap here.",
            0,
        );
        let bg = Color::Rgb(25, 25, 35);
        let lines = build_perm_content(&perm, 44, bg);
        let text = lines_text(&lines);

        assert!(text.contains("native"));
        assert!(text.contains("per-tool"));
        assert!(text.contains("permissions"));
        assert!(!text.contains('\u{2026}'));
        assert!(lines.len() >= 7);
    }
}
