//! MCP manager and custom-command wizard overlay.

use crate::mcp_ui::{McpUi, McpUiView, selected_index, sorted_server_names};
use crate::{App, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) fn render_mcp_ui(f: &mut Frame, app: &App, messages_area: Rect) {
    let Some(ui) = &app.overlays.mcp_ui else {
        return;
    };
    if messages_area.width < 30 || messages_area.height < 8 {
        return;
    }
    let width = messages_area.width.saturating_sub(2).min(92);
    let height = messages_area.height.saturating_sub(1).min(28);
    let area = centered_rect(messages_area, width, height);
    f.render_widget(Clear, area);

    let bg = Color::Rgb(22, 24, 28);
    let title = format!(" {} ", title_for(ui));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(clr().prompt).bg(bg))
        .title(Span::styled(
            title,
            Style::default()
                .fg(clr().prompt)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left);
    let inner = block.inner(area);
    f.render_widget(block.style(Style::default().bg(bg)), area);
    render_mcp_body(f, app, inner, bg);
}

fn render_mcp_body(f: &mut Frame, app: &App, area: Rect, bg: Color) {
    let Some(ui) = &app.overlays.mcp_ui else {
        return;
    };
    match &ui.view {
        McpUiView::Dashboard => render_dashboard(f, app, ui, area, bg),
        McpUiView::CustomName => render_custom_name(f, ui, area, bg),
        McpUiView::CustomCommand { name } => render_custom_command(f, ui, name, area, bg),
        McpUiView::CustomPreview(draft) => render_preview(f, draft, area, bg),
        McpUiView::ConfirmRemove { name } => render_remove_confirm(f, name, area, bg),
    }
}

fn render_dashboard(f: &mut Frame, app: &App, ui: &McpUi, area: Rect, bg: Color) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(5),
            Constraint::Length(8),
            Constraint::Length(1),
        ])
        .split(area);
    render_server_list(f, app, ui, chunks[0], bg);
    render_selected_detail(f, app, chunks[1], bg);
    render_footer(
        f,
        "a add custom | t test | r reload | d remove | Esc close",
        chunks[2],
        bg,
    );
}

fn render_server_list(f: &mut Frame, app: &App, ui: &McpUi, area: Rect, bg: Color) {
    let names = sorted_server_names(app);
    let items = if names.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "  No MCP servers configured. Press a to add a custom command.",
            Style::default().fg(clr().dim).bg(bg),
        )))]
    } else {
        build_server_items(app, ui, &names, area.width.saturating_sub(2) as usize, bg)
    };
    f.render_widget(List::new(items).style(Style::default().bg(bg)), area);
}

fn build_server_items(
    app: &App,
    ui: &McpUi,
    names: &[String],
    width: usize,
    bg: Color,
) -> Vec<ListItem<'static>> {
    let selected = ui.selected.min(names.len().saturating_sub(1));
    names
        .iter()
        .enumerate()
        .map(|(idx, name)| server_item(app, name, idx == selected, width, bg))
        .collect()
}

fn server_item(
    app: &App,
    name: &str,
    selected: bool,
    width: usize,
    bg: Color,
) -> ListItem<'static> {
    let cfg = app.config.mcp.get(name);
    let marker = if selected { " > " } else { "   " };
    let restart = cfg
        .filter(|c| c.auto_restart)
        .map(|_| "on")
        .unwrap_or("off");
    let command = cfg.map(command_summary).unwrap_or_default();
    let row = fit_line(
        &format!("{marker}{name:<18} restart:{restart:<3} {command}"),
        width,
    );
    let style = if selected {
        Style::default()
            .fg(Color::Black)
            .bg(clr().assistant)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(clr().text).bg(bg)
    };
    ListItem::new(Line::from(Span::styled(row, style)))
}

fn render_selected_detail(f: &mut Frame, app: &App, area: Rect, bg: Color) {
    let names = sorted_server_names(app);
    let Some(name) = names.get(selected_index(app)) else {
        return;
    };
    let Some(cfg) = app.config.mcp.get(name) else {
        return;
    };
    let lines = vec![
        line("Name", name, bg),
        line("Command", &cfg.command, bg),
        line("Args", &args_summary(&cfg.args), bg),
        line("CWD", cfg.cwd.as_deref().unwrap_or("(code-cli cwd)"), bg),
        line("Timeout", &format!("{}s", cfg.timeout_secs), bg),
        line("Env", &env_summary(cfg.env.len()), bg),
    ];
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(bg)),
        area,
    );
}

fn render_custom_name(f: &mut Frame, ui: &McpUi, area: Rect, bg: Color) {
    let lines = form_lines(
        "Server name",
        "Use letters, numbers, '-' or '_'.",
        &field_with_cursor(&ui.input, ui.cursor, area.width),
        ui.error.as_deref(),
        bg,
    );
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(bg)),
        area,
    );
}

fn render_custom_command(f: &mut Frame, ui: &McpUi, name: &str, area: Rect, bg: Color) {
    let lines = form_lines(
        "Paste command",
        &format!("Server: {name}. Example: npx.cmd -y @vendor/server C:/repo"),
        &field_with_cursor(&ui.input, ui.cursor, area.width),
        ui.error.as_deref(),
        bg,
    );
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(bg)),
        area,
    );
}

fn render_preview(f: &mut Frame, draft: &crate::mcp_ui::McpCustomDraft, area: Rect, bg: Color) {
    let lines = vec![
        Line::from(""),
        line("Name", &draft.name, bg),
        line("Command", &draft.config.command, bg),
        line("Args", &args_summary(&draft.config.args), bg),
        line(
            "CWD",
            draft.config.cwd.as_deref().unwrap_or("(code-cli cwd)"),
            bg,
        ),
        line("Timeout", &format!("{}s", draft.config.timeout_secs), bg),
        line("Auto restart", "on", bg),
        line("Env", "inherited from code-cli process", bg),
        Line::from(""),
        dim("Enter to test and save | e edit | Esc cancel", bg),
    ];
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(bg)),
        area,
    );
}

fn render_remove_confirm(f: &mut Frame, name: &str, area: Rect, bg: Color) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!("Remove MCP server '{name}'?"),
            Style::default()
                .fg(clr().error)
                .bg(bg)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        dim("Enter remove | Esc cancel", bg),
    ];
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(bg)),
        area,
    );
}

fn form_lines(
    label: &str,
    hint: &str,
    value: &str,
    error: Option<&str>,
    bg: Color,
) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        line(label, value, bg),
        dim(hint, bg),
        Line::from(""),
        dim("Enter next | Esc cancel", bg),
    ];
    if let Some(error) = error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Error: {error}"),
            Style::default().fg(clr().error).bg(bg),
        )));
    }
    lines
}

fn render_footer(f: &mut Frame, text: &str, area: Rect, bg: Color) {
    f.render_widget(
        Paragraph::new(dim(text, bg)).alignment(Alignment::Center),
        area,
    );
}

fn title_for(ui: &McpUi) -> &'static str {
    match ui.view {
        McpUiView::Dashboard => "MCP Servers",
        McpUiView::CustomName => "Add MCP Server",
        McpUiView::CustomCommand { .. } => "Custom Command",
        McpUiView::CustomPreview(_) => "Review MCP Server",
        McpUiView::ConfirmRemove { .. } => "Remove MCP Server",
    }
}

fn line(label: &str, value: &str, bg: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("  {label:<12} "),
            Style::default().fg(clr().dim).bg(bg),
        ),
        Span::styled(value.to_string(), Style::default().fg(clr().text).bg(bg)),
    ])
}

fn dim(text: &str, bg: Color) -> Line<'static> {
    Line::from(Span::styled(
        format!("  {text}"),
        Style::default().fg(clr().dim).bg(bg),
    ))
}

fn command_summary(cfg: &code_cli_core::config::McpServerConfig) -> String {
    if cfg.args.is_empty() {
        cfg.command.clone()
    } else {
        format!("{} {}", cfg.command, cfg.args.join(" "))
    }
}

fn args_summary(args: &[String]) -> String {
    if args.is_empty() {
        "(none)".to_string()
    } else {
        args.join(" ")
    }
}

fn env_summary(count: usize) -> String {
    if count == 0 {
        "inherited".to_string()
    } else {
        format!("{count} overrides")
    }
}

fn field_with_cursor(input: &str, cursor: usize, width: u16) -> String {
    let mut chars = input.chars().collect::<Vec<_>>();
    let cursor = cursor.min(chars.len());
    chars.insert(cursor, '|');
    fit_line(
        &chars.into_iter().collect::<String>(),
        width.saturating_sub(18) as usize,
    )
}

fn fit_line(text: &str, max_width: usize) -> String {
    if text.width() <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 3;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width > max_width {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push_str("...");
    out
}

fn centered_rect(parent: Rect, width: u16, height: u16) -> Rect {
    Rect {
        x: parent.x + (parent.width.saturating_sub(width)) / 2,
        y: parent.y + (parent.height.saturating_sub(height)) / 2,
        width,
        height,
    }
}
