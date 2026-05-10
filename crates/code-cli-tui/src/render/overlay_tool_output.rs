use crate::{App, ToolOutputRecord, app::ToolOutputViewer, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

use super::overlay_shared::{centered_rect, fit_line};

pub(crate) fn render_tool_output_viewer(f: &mut Frame, app: &App, messages_area: Rect) {
    let viewer = match &app.overlays.tool_output_viewer {
        Some(viewer) => viewer,
        None => return,
    };

    let width = messages_area
        .width
        .saturating_sub(2)
        .min(110)
        .max(messages_area.width.min(20));
    let height = messages_area
        .height
        .saturating_sub(1)
        .min(28)
        .max(messages_area.height.min(8));
    if width == 0 || height == 0 {
        return;
    }
    let area = centered_rect(messages_area, width, height);
    let bg = Color::Rgb(22, 24, 28);
    f.render_widget(Clear, area);
    render_solid_background(f, area, bg);

    let match_count = tool_output_match_count(app);
    let visible_output = visible_tool_output(app);
    let border = visible_output
        .map(|(_, output)| {
            if output.is_error {
                clr().error
            } else {
                clr().tool
            }
        })
        .unwrap_or(clr().dim);
    let selected_label = visible_output
        .and_then(|(idx, _)| tool_output_match_position(app, idx))
        .unwrap_or(0);
    let output_name = visible_output
        .map(|(_, output)| output.name.as_str())
        .unwrap_or("no match");
    let title = fit_line(
        &format!(
            " Tool Output {}/{} of {} - {} ",
            selected_label,
            match_count,
            app.tool_outputs.len(),
            output_name
        ),
        width as usize,
    );
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border).bg(bg))
        .title(Span::styled(
            title,
            Style::default().fg(border).add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);

    let inner = block.inner(area);
    f.render_widget(block.style(Style::default().bg(bg)), area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let summary = tool_output_header_lines(visible_output, viewer, selected_label, match_count, bg);
    f.render_widget(
        Paragraph::new(summary).style(Style::default().bg(bg)),
        chunks[0],
    );

    let body = if match_count == 0 {
        "No tool outputs match the current filter."
    } else if visible_output.is_some_and(|(_, output)| output.content.is_empty()) {
        "(empty output)"
    } else {
        visible_output
            .map(|(_, output)| output.content.as_str())
            .unwrap_or("No tool outputs match the current filter.")
    };
    let body_style = if visible_output.is_some_and(|(_, output)| output.is_error) {
        Style::default().fg(clr().error).bg(bg)
    } else {
        Style::default().fg(clr().text).bg(bg)
    };
    let body_scroll =
        clamped_tool_output_scroll(body, chunks[1].width, chunks[1].height, viewer.scroll);
    f.render_widget(
        Paragraph::new(body)
            .style(body_style)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((body_scroll, 0)),
        chunks[1],
    );

    let footer = format!(
        "  {} chars - {} lines - PageUp/PageDown scroll - Esc close",
        visible_output
            .map(|(_, output)| output.char_count)
            .unwrap_or(0),
        visible_output
            .map(|(_, output)| output.line_count)
            .unwrap_or(0)
    );
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            footer,
            Style::default().fg(clr().dim).bg(bg),
        ))),
        chunks[2],
    );
}

fn render_solid_background(f: &mut Frame, area: Rect, bg: Color) {
    let lines = (0..area.height)
        .map(|_| {
            Line::from(Span::styled(
                " ".repeat(area.width as usize),
                Style::default().bg(bg),
            ))
        })
        .collect::<Vec<_>>();
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(bg)), area);
}

fn tool_output_header_lines(
    visible_output: Option<(usize, &ToolOutputRecord)>,
    viewer: &ToolOutputViewer,
    selected_label: usize,
    match_count: usize,
    bg: Color,
) -> Vec<Line<'static>> {
    let status_color = visible_output
        .map(|(_, output)| {
            if output.is_error {
                clr().error
            } else {
                clr().success
            }
        })
        .unwrap_or(clr().dim);
    let status = visible_output
        .map(|(_, output)| if output.is_error { "ERROR" } else { "OK" })
        .unwrap_or("NO MATCH");
    let meta = visible_output
        .map(|(idx, output)| {
            format!(
                "  {}  {}  match {}/{}  record #{}  {}",
                status,
                output.name,
                selected_label,
                match_count,
                idx.saturating_add(1),
                format_output_size(output)
            )
        })
        .unwrap_or_else(|| {
            format!(
                "  {}  match 0/{}  filter: {}",
                status,
                match_count,
                filter_label(viewer)
            )
        });
    let summary = visible_output
        .map(|(_, output)| first_summary_line(output))
        .unwrap_or_else(|| "No matching output".to_string());
    let search = if viewer.search.is_empty() {
        "(type to filter)".to_string()
    } else {
        viewer.search.clone()
    };
    vec![
        Line::from(vec![
            Span::styled(
                format!("  {status} "),
                Style::default()
                    .fg(status_color)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                meta.trim_start_matches(&format!("  {status} ")).to_string(),
                Style::default().fg(clr().dim).bg(bg),
            ),
        ]),
        Line::from(Span::styled(
            format!("  summary: {summary}"),
            Style::default().fg(clr().text).bg(bg),
        )),
        Line::from(Span::styled(
            format!(
                "  filter: {}  search: {}  Up/Down select - Ctrl+E errors - Ctrl+C copy - Ctrl+S save",
                filter_label(viewer),
                search
            ),
            Style::default().fg(Color::Rgb(100, 100, 100)).bg(bg),
        )),
    ]
}

fn first_summary_line(output: &ToolOutputRecord) -> String {
    output
        .summary
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("(no summary)")
        .to_string()
}

fn filter_label(viewer: &ToolOutputViewer) -> &'static str {
    if viewer.error_only {
        "errors only"
    } else {
        "all"
    }
}

fn format_output_size(output: &ToolOutputRecord) -> String {
    format!(
        "{} lines / {}",
        output.line_count,
        format_char_count(output.char_count)
    )
}

fn format_char_count(chars: usize) -> String {
    if chars < 1000 {
        format!("{chars} chars")
    } else {
        format!("{:.1}k chars", chars as f64 / 1000.0)
    }
}

pub(crate) fn render_help_overlay(f: &mut Frame, app: &App, messages_area: Rect) {
    let width = messages_area
        .width
        .saturating_sub(2)
        .min(76)
        .max(messages_area.width.min(24));
    // Grow the help overlay to fit available vertical space (cap at 30 so a
    // tall terminal doesn't end up with a half-empty modal); the previous
    // hard 18-row ceiling clipped the keybindings list on standard 24-row
    // shells, leaving the user without a complete reference.
    let height = messages_area
        .height
        .saturating_sub(1)
        .min(30)
        .max(messages_area.height.min(8));
    if width == 0 || height == 0 {
        return;
    }
    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);

    let bg = Color::Rgb(22, 24, 28);
    let mode = current_mode_label(app);
    let lines = vec![
        Line::from(Span::styled(
            format!("  Mode: {}", mode),
            Style::default().fg(clr().system).bg(bg),
        )),
        Line::from(""),
        Line::from("  Ctrl+F   Search conversation"),
        Line::from("  Ctrl+T   Open tool output explorer"),
        Line::from("  Ctrl+P   Command palette"),
        Line::from("  Ctrl+O   Toggle tool details"),
        Line::from("  Ctrl+B   Toggle workspace panel"),
        Line::from("  @        Mention a file or directory"),
        Line::from("  Alt+Up   Previous input"),
        Line::from("  Alt+Down Next input"),
        Line::from("  ?        Toggle this help"),
        Line::from(""),
        Line::from("  Tool explorer: type to search, Ctrl+E errors, Ctrl+C copy, Ctrl+S save"),
        Line::from("  Command palette: type to filter, Ctrl+D favorite"),
        Line::from("  Search: Enter next, Shift+Enter previous, Esc close"),
        Line::from("  Scroll: PageUp/PageDown"),
    ];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(clr().accent).bg(bg))
        .title(Span::styled(
            " Shortcuts ",
            Style::default()
                .fg(clr().accent)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .style(Style::default().bg(bg)),
        area,
    );
}

fn current_mode_label(app: &App) -> &'static str {
    if app.overlays.tool_output_viewer.is_some() {
        "tool output"
    } else if app.conversation_search.is_some() {
        "conversation search"
    } else if app.overlays.mcp_ui.is_some() {
        "mcp manager"
    } else if app.pending_permission.is_some() {
        "permission"
    } else if app.overlays.picker.is_some() {
        "picker"
    } else if app.menu_visible {
        "slash menu"
    } else if app.is_streaming {
        "streaming"
    } else if app.config.tui.vim_mode && app.vim_normal {
        "vim normal"
    } else {
        "input"
    }
}

fn tool_output_match_count(app: &App) -> usize {
    let Some(viewer) = &app.overlays.tool_output_viewer else {
        return 0;
    };
    let needle = viewer.search.to_lowercase();
    app.tool_outputs
        .iter()
        .filter(|output| tool_output_matches(output, viewer.error_only, &needle))
        .count()
}

fn tool_output_match_position(app: &App, selected_idx: usize) -> Option<usize> {
    let viewer = app.overlays.tool_output_viewer.as_ref()?;
    let needle = viewer.search.to_lowercase();
    let mut position = 0;
    for (idx, output) in app.tool_outputs.iter().enumerate() {
        if !tool_output_matches(output, viewer.error_only, &needle) {
            continue;
        }
        position += 1;
        if idx == selected_idx {
            return Some(position);
        }
    }
    None
}

fn visible_tool_output(app: &App) -> Option<(usize, &ToolOutputRecord)> {
    let viewer = app.overlays.tool_output_viewer.as_ref()?;
    let needle = viewer.search.to_lowercase();
    if let Some(output) = app
        .tool_outputs
        .get(viewer.selected)
        .filter(|output| tool_output_matches(output, viewer.error_only, &needle))
    {
        return Some((viewer.selected, output));
    }
    app.tool_outputs
        .iter()
        .enumerate()
        .find(|(_, output)| tool_output_matches(output, viewer.error_only, &needle))
}

fn tool_output_matches(output: &ToolOutputRecord, error_only: bool, needle: &str) -> bool {
    if error_only && !output.is_error {
        return false;
    }
    needle.is_empty()
        || output.name.to_lowercase().contains(needle)
        || output.summary.to_lowercase().contains(needle)
        || output.content.to_lowercase().contains(needle)
}

fn clamped_tool_output_scroll(body: &str, width: u16, height: u16, requested: u16) -> u16 {
    if width == 0 || height == 0 {
        return 0;
    }
    let line_count = Paragraph::new(body)
        .wrap(ratatui::widgets::Wrap { trim: false })
        .line_count(width)
        .max(1);
    let max_scroll = line_count
        .saturating_sub(height as usize)
        .min(u16::MAX as usize) as u16;
    requested.min(max_scroll)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_output_scroll_clamps_to_rendered_body_height() {
        let body = "one\ntwo\nthree";

        assert_eq!(clamped_tool_output_scroll(body, 20, 2, u16::MAX), 1);
        assert_eq!(clamped_tool_output_scroll(body, 20, 4, u16::MAX), 0);
    }

    #[test]
    fn tool_output_filter_respects_error_toggle() {
        let output = ToolOutputRecord {
            name: "Bash".to_string(),
            summary: "cargo test failed".to_string(),
            content: "error".to_string(),
            char_count: 5,
            line_count: 1,
            is_error: true,
            tool_use_id: None,
        };

        assert!(tool_output_matches(&output, true, "cargo"));
        assert!(!tool_output_matches(&output, false, "missing"));
    }

    #[test]
    fn tool_output_header_summarizes_selected_output() {
        let output = ToolOutputRecord {
            name: "Read".to_string(),
            summary: "\nread src/main.rs, 10 lines\n".to_string(),
            content: "body".to_string(),
            char_count: 1530,
            line_count: 10,
            is_error: false,
            tool_use_id: Some("tool-1".to_string()),
        };
        let viewer = ToolOutputViewer {
            selected: 0,
            scroll: 0,
            search: "main".to_string(),
            error_only: false,
        };

        let lines =
            tool_output_header_lines(Some((0, &output)), &viewer, 1, 3, Color::Rgb(0, 0, 0));
        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert!(rendered.contains("OK"));
        assert!(rendered.contains("Read"));
        assert!(rendered.contains("match 1/3"));
        assert!(rendered.contains("10 lines / 1.5k chars"));
        assert!(rendered.contains("summary: read src/main.rs, 10 lines"));
        assert!(rendered.contains("search: main"));
    }

    #[test]
    fn tool_output_header_reports_error_filter_without_match() {
        let viewer = ToolOutputViewer {
            selected: 0,
            scroll: 0,
            search: String::new(),
            error_only: true,
        };

        let lines = tool_output_header_lines(None, &viewer, 0, 0, Color::Rgb(0, 0, 0));
        let rendered = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<String>();

        assert!(rendered.contains("NO MATCH"));
        assert!(rendered.contains("filter: errors only"));
        assert!(rendered.contains("No matching output"));
    }

    #[test]
    fn char_count_is_compact() {
        assert_eq!(format_char_count(999), "999 chars");
        assert_eq!(format_char_count(1530), "1.5k chars");
    }
}
