use crate::clr;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::sync::LazyLock;
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::SyntaxSet;

/// Lazily loaded syntax set + dark theme for code highlighting
static SYNTAX_SET: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEME: LazyLock<Theme> = LazyLock::new(|| {
    let ts = ThemeSet::load_defaults();
    ts.themes["base16-ocean.dark"].clone()
});

/// Fast check: does the text contain markdown syntax worth parsing?
/// Skips the full parser for plain text (saves ~3ms per message).
fn has_markdown_syntax(text: &str) -> bool {
    let sample: String = text.chars().take(500).collect();
    sample.contains('#')
        || sample.contains('*')
        || sample.contains('`')
        || sample.contains('[')
        || sample.contains('>')
        || sample.contains('|')
        || sample.contains("- ")
        || sample.contains("1. ")
        || sample.contains("---")
        || sample.contains("```")
}

/// Convert markdown text to styled ratatui Lines.
pub fn render_markdown(text: &str) -> Vec<Line<'static>> {
    // Fast path: plain text without markdown syntax
    if !has_markdown_syntax(text) {
        return text
            .lines()
            .map(|line| {
                Line::from(Span::styled(
                    line.to_string(),
                    Style::default().fg(clr().text),
                ))
            })
            .collect();
    }

    let parser = Parser::new_ext(text, Options::ENABLE_TABLES);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut current_spans: Vec<Span<'static>> = Vec::new();

    let mut in_code_block = false;
    let mut code_block_lang = String::new();
    let mut code_block_content = String::new();

    let mut bold = false;
    let mut italic = false;
    let mut in_heading = false;
    let mut heading_level: u8 = 0;
    let mut list_number: Option<u64> = None;
    // Table state
    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                flush_line(&mut current_spans, &mut lines);
                in_heading = true;
                heading_level = level as u8;
            }
            Event::End(TagEnd::Heading(_)) => {
                let style = Style::default()
                    .fg(Color::Rgb(120, 180, 255))
                    .add_modifier(Modifier::BOLD);
                let prefix = match heading_level {
                    1 => "\u{2501}\u{2501} ",
                    2 => "\u{2500}\u{2500} ",
                    _ => "# ",
                };
                let mut heading_spans = vec![Span::styled(prefix.to_string(), style)];
                heading_spans.extend(
                    current_spans
                        .drain(..)
                        .map(|s| Span::styled(s.content.to_string(), style)),
                );
                lines.push(Line::from(heading_spans));
                in_heading = false;
            }

            Event::Start(Tag::CodeBlock(kind)) => {
                flush_line(&mut current_spans, &mut lines);
                in_code_block = true;
                code_block_content.clear();
                code_block_lang = match kind {
                    CodeBlockKind::Fenced(lang) => lang.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
            }
            Event::End(TagEnd::CodeBlock) => {
                render_code_block(&code_block_lang, &code_block_content, &mut lines);
                code_block_content.clear();
                code_block_lang.clear();
                in_code_block = false;
            }

            Event::Start(Tag::Emphasis) => {
                italic = true;
            }
            Event::End(TagEnd::Emphasis) => {
                italic = false;
            }

            Event::Start(Tag::Table(_)) => {
                flush_line(&mut current_spans, &mut lines);
                in_table = true;
                table_rows.clear();
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                // Render the collected table with aligned columns
                if !table_rows.is_empty() {
                    let col_count = table_rows.iter().map(|r| r.len()).max().unwrap_or(0);
                    let mut col_widths = vec![0usize; col_count];
                    for row in &table_rows {
                        for (i, cell) in row.iter().enumerate() {
                            col_widths[i] = col_widths[i].max(cell.chars().count());
                        }
                    }
                    let border_color = Style::default().fg(Color::Rgb(100, 100, 100));
                    let header_style = Style::default()
                        .fg(Color::Rgb(120, 180, 255))
                        .add_modifier(Modifier::BOLD);
                    let cell_style = Style::default().fg(clr().text);

                    for (row_idx, row) in table_rows.iter().enumerate() {
                        let mut spans_row: Vec<Span<'static>> =
                            vec![Span::styled(" ", border_color)];
                        for (i, cell) in row.iter().enumerate() {
                            let w = col_widths.get(i).copied().unwrap_or(0);
                            let padded = format!(" {:<w$} ", cell, w = w);
                            let style = if row_idx == 0 {
                                header_style
                            } else {
                                cell_style
                            };
                            spans_row.push(Span::styled(padded, style));
                            if i < row.len() - 1 {
                                spans_row.push(Span::styled("\u{2502}", border_color));
                            }
                        }
                        lines.push(Line::from(spans_row));
                        // Separator after header
                        if row_idx == 0 {
                            let sep: String = col_widths
                                .iter()
                                .map(|w| "\u{2500}".repeat(w + 2))
                                .collect::<Vec<_>>()
                                .join("\u{253C}");
                            lines.push(Line::from(Span::styled(format!(" {}", sep), border_color)));
                        }
                    }
                    lines.push(Line::from(""));
                }
            }
            Event::Start(Tag::TableHead) => {}
            Event::End(TagEnd::TableHead) => {
                if !current_row.is_empty() {
                    table_rows.push(std::mem::take(&mut current_row));
                }
            }
            Event::Start(Tag::TableRow) => {
                current_row.clear();
            }
            Event::End(TagEnd::TableRow) => {
                if !current_row.is_empty() {
                    table_rows.push(std::mem::take(&mut current_row));
                }
            }
            Event::Start(Tag::TableCell) => {
                current_cell.clear();
            }
            Event::End(TagEnd::TableCell) => {
                current_row.push(std::mem::take(&mut current_cell));
            }

            Event::Start(Tag::Strong) => {
                bold = true;
            }
            Event::End(TagEnd::Strong) => {
                bold = false;
            }

            Event::Code(code) => {
                let style = Style::default()
                    .fg(Color::Rgb(230, 180, 80))
                    .bg(Color::Rgb(50, 50, 50));
                current_spans.push(Span::styled(format!("`{}`", code), style));
            }

            Event::Start(Tag::List(num)) => {
                flush_line(&mut current_spans, &mut lines);
                list_number = num;
            }
            Event::End(TagEnd::List(_)) => {
                list_number = None;
            }
            Event::Start(Tag::Item) => {
                flush_line(&mut current_spans, &mut lines);
                let bullet = if let Some(n) = list_number {
                    let s = format!("  {}. ", n);
                    list_number = Some(n + 1);
                    s
                } else {
                    "  \u{2022} ".to_string()
                };
                current_spans.push(Span::styled(
                    bullet,
                    Style::default().fg(Color::Rgb(120, 180, 255)),
                ));
            }
            Event::End(TagEnd::Item) => {
                flush_line(&mut current_spans, &mut lines);
            }

            Event::Start(Tag::Link { .. }) => {
                current_spans.push(Span::styled(
                    "[",
                    Style::default().fg(Color::Rgb(100, 180, 255)),
                ));
            }
            Event::End(TagEnd::Link) => {
                current_spans.push(Span::styled(
                    "]",
                    Style::default().fg(Color::Rgb(100, 180, 255)),
                ));
            }

            Event::Start(Tag::BlockQuote(_)) => {
                flush_line(&mut current_spans, &mut lines);
                current_spans.push(Span::styled(
                    "\u{258E} ",
                    Style::default().fg(Color::Rgb(136, 136, 136)),
                ));
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush_line(&mut current_spans, &mut lines);
            }

            Event::Start(Tag::Paragraph) => {}
            Event::End(TagEnd::Paragraph) => {
                flush_line(&mut current_spans, &mut lines);
                lines.push(Line::from(""));
            }

            Event::Text(text) => {
                if in_table {
                    current_cell.push_str(&text);
                } else if in_code_block {
                    code_block_content.push_str(&text);
                } else {
                    let mut style = Style::default();
                    if bold {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if italic {
                        style = style.add_modifier(Modifier::ITALIC);
                    }
                    if in_heading {
                        style = style
                            .fg(Color::Rgb(120, 180, 255))
                            .add_modifier(Modifier::BOLD);
                    }
                    current_spans.push(Span::styled(text.to_string(), style));
                }
            }

            Event::SoftBreak => {
                current_spans.push(Span::raw(" "));
            }
            Event::HardBreak => {
                flush_line(&mut current_spans, &mut lines);
            }

            Event::Rule => {
                flush_line(&mut current_spans, &mut lines);
                lines.push(Line::from(Span::styled(
                    "\u{2500}".repeat(32),
                    Style::default().fg(Color::Rgb(100, 100, 100)),
                )));
            }

            _ => {}
        }
    }

    flush_line(&mut current_spans, &mut lines);
    lines
}

/// Render a code block with syntax highlighting.
/// Skips syntect for long blocks (>50 lines) to avoid UI freeze.
fn render_code_block(lang: &str, code: &str, lines: &mut Vec<Line<'static>>) {
    let bg = Color::Rgb(40, 40, 40);
    let line_count = code.lines().count();

    // Skip syntax highlighting for long code blocks to prevent freeze
    let syntax = if line_count > 50 {
        None
    } else if !lang.is_empty() {
        SYNTAX_SET.find_syntax_by_token(lang)
    } else {
        None
    };

    let border_style = Style::default().fg(Color::Rgb(100, 100, 100)).bg(bg);
    let line_num_style = Style::default().fg(Color::Rgb(80, 80, 80)).bg(bg);

    // Header — matches streaming format so stream→complete doesn't shift layout.
    let header_label = if lang.is_empty() { "code" } else { lang };
    lines.push(Line::from(Span::styled(
        format!("\u{250C}\u{2500} {} \u{2500}", header_label),
        border_style,
    )));

    match syntax {
        Some(syntax) => {
            use syntect::easy::HighlightLines;
            let mut highlighter = HighlightLines::new(syntax, &THEME);
            for (i, line) in code.lines().enumerate() {
                let ranges = highlighter
                    .highlight_line(line, &SYNTAX_SET)
                    .unwrap_or_default();
                let mut spans: Vec<Span<'static>> = vec![
                    Span::styled(format!(" {:3} ", i + 1), line_num_style),
                    Span::styled("\u{2502} ", border_style),
                ];
                for (style, text) in ranges {
                    let fg = Color::Rgb(style.foreground.r, style.foreground.g, style.foreground.b);
                    let mut ratatui_style = Style::default().fg(fg).bg(bg);
                    if style
                        .font_style
                        .contains(syntect::highlighting::FontStyle::BOLD)
                    {
                        ratatui_style = ratatui_style.add_modifier(Modifier::BOLD);
                    }
                    if style
                        .font_style
                        .contains(syntect::highlighting::FontStyle::ITALIC)
                    {
                        ratatui_style = ratatui_style.add_modifier(Modifier::ITALIC);
                    }
                    spans.push(Span::styled(text.to_string(), ratatui_style));
                }
                lines.push(Line::from(spans));
            }
        }
        None => {
            let code_style = Style::default().fg(Color::Rgb(200, 200, 200)).bg(bg);
            for (i, line) in code.lines().enumerate() {
                lines.push(Line::from(vec![
                    Span::styled(format!(" {:3} ", i + 1), line_num_style),
                    Span::styled(format!("\u{2502} {}", line), code_style),
                ]));
            }
        }
    }

    lines.push(Line::from(Span::styled(
        "\u{2514}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}",
        border_style,
    )));
}

fn flush_line(spans: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>) {
    if !spans.is_empty() {
        lines.push(Line::from(std::mem::take(spans)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_has_markdown_syntax() {
        assert!(has_markdown_syntax("# Hello"));
        assert!(has_markdown_syntax("**bold**"));
        assert!(has_markdown_syntax("`code`"));
        assert!(has_markdown_syntax("```rust\nfn main() {}\n```"));
        assert!(has_markdown_syntax("- list item"));
        assert!(has_markdown_syntax("> quote"));
        assert!(has_markdown_syntax("| A | B |"));
        assert!(!has_markdown_syntax("plain text without any markdown"));
        assert!(!has_markdown_syntax("just a normal sentence"));
    }

    #[test]
    fn test_render_markdown_plain_text() {
        let lines = render_markdown("hello world");
        assert!(!lines.is_empty());
    }

    #[test]
    fn test_render_markdown_heading() {
        let lines = render_markdown("# Title");
        let text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect();
        assert!(text.contains("Title"));
    }

    #[test]
    fn test_render_markdown_code_block() {
        let lines = render_markdown("```rust\nlet x = 1;\n```");
        assert!(lines.len() >= 3); // top border + code + bottom border
    }

    #[test]
    fn test_render_markdown_bold() {
        let lines = render_markdown("**bold text**");
        assert!(!lines.is_empty());
    }

    #[test]
    fn test_render_markdown_table() {
        let md = "| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |";
        let lines = render_markdown(md);
        let text = rendered_text(&lines);

        assert!(text.contains("A"));
        assert!(text.contains("B"));
        assert!(text.contains("\u{2502}"));
        assert!(text.contains("\u{2500}"));
        assert!(!text.contains("|---|---|"));
    }

    #[test]
    fn test_render_markdown_list() {
        let lines = render_markdown("- item 1\n- item 2");
        let text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.content.to_string()))
            .collect();
        assert!(text.contains("item 1"));
        assert!(text.contains("item 2"));
    }

    fn rendered_text(lines: &[Line<'static>]) -> String {
        lines
            .iter()
            .flat_map(|line| line.spans.iter().map(|span| span.content.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
