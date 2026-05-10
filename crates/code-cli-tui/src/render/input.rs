//! Input box rendering: prompt, multiline content, cursor, search modes, and
//! the prompt-local pet affordance.

use crate::render::pet;
use crate::{ActivityStatus, App, ConversationSearch, HistorySearch, clr};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Frames advance once per `PET_FRAME_DIVISOR` event-loop ticks. With a
/// poll period of 16-50 ms that gives ~200-800 ms per frame: slow enough
/// to read, fast enough to feel alive.
const PET_FRAME_DIVISOR: u32 = 14;

pub(crate) fn render_input(f: &mut Frame, app: &App, area: Rect) {
    // Wipe the input area first so the new frame's box body / pet face
    // don't overlay residue from a previous frame's larger box. The
    // input height is `input_lines.clamp(1,10) + 2` in `layout_areas`
    // — a multi-line paste shrinking back to one line is the most
    // common shrink path. Without this clear, the rows the old top
    // border + pet face occupied stay visible until something else
    // overwrites them, surfacing as stacked "Message queued" headers
    // and doubled pet faces.
    f.render_widget(Clear, area);
    if let Some(hs) = &app.history_search {
        render_history_search(f, hs, area);
        return;
    }
    if let Some(search) = &app.conversation_search {
        render_conversation_search(f, search, area);
        return;
    }
    let border_color = input_border_color(app);
    let title = input_title(app);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(Span::styled(
            format!(" {} ", title),
            Style::default()
                .fg(border_color)
                .add_modifier(Modifier::BOLD),
        ))
        .title_alignment(Alignment::Left)
        .border_style(Style::default().fg(border_color));
    let inner = block.inner(area);
    f.render_widget(block, area);

    render_input_content(f, app, inner);
    render_prompt_pet(f, app, area);

    if !app.is_streaming || app.pending_ask_user.is_some() {
        render_input_cursor(f, app, area);
    }
}

fn render_prompt_pet(f: &mut Frame, app: &App, input_area: Rect) {
    let Some(kind) = app.current_pet else {
        return;
    };
    let has_workspace_activity = app
        .workspace
        .activity_items
        .iter()
        .any(|item| item.status == ActivityStatus::Running);
    let frame_seq = app.frame / PET_FRAME_DIVISOR;
    let loved = app
        .pet_loved_until
        .is_some_and(|until| until > std::time::Instant::now());
    let lines = pet::pet_lines(
        kind,
        prompt_pet_status(app),
        app.is_streaming,
        has_workspace_activity,
        frame_seq,
        loved,
    );
    let Some(face) = lines.into_iter().nth(1) else {
        return;
    };
    let Some(pet_area) = prompt_pet_area(input_area, face.width() as u16) else {
        return;
    };
    app.pet_click_area.set(Some(pet_area));
    f.render_widget(Paragraph::new(face), pet_area);
}

fn prompt_pet_status(app: &App) -> ActivityStatus {
    if app.workspace.last_error.is_some() {
        return ActivityStatus::Error;
    }
    if app.is_streaming
        || app
            .workspace
            .activity_items
            .iter()
            .any(|item| item.status == ActivityStatus::Running)
    {
        return ActivityStatus::Running;
    }
    ActivityStatus::Success
}

fn prompt_pet_area(input_area: Rect, face_width: u16) -> Option<Rect> {
    let min_width = face_width.saturating_add(16);
    if face_width == 0 || input_area.width < min_width || input_area.height < 3 {
        return None;
    }
    Some(Rect {
        x: input_area
            .right()
            .saturating_sub(face_width.saturating_add(2)),
        y: input_area.y,
        width: face_width,
        height: 1,
    })
}

fn input_title(app: &App) -> String {
    if auth_setup_active(app) {
        "Message".to_string()
    } else if app.pending_ask_user.is_some() {
        "Answer AskUser".to_string()
    } else if app
        .interview_prompt
        .as_ref()
        .is_some_and(|prompt| prompt.question.is_some())
    {
        "Answer Interview".to_string()
    } else if app.input.starts_with('/') {
        "Command".to_string()
    } else if app.is_streaming {
        "Message queued".to_string()
    } else {
        "Message".to_string()
    }
}

fn render_conversation_search(f: &mut Frame, search: &ConversationSearch, area: Rect) {
    let count = search.matches.len();
    let selected = if count == 0 { 0 } else { search.selected + 1 };
    let search_line = Line::from(vec![
        Span::styled("find: ", Style::default().fg(clr().dim)),
        Span::styled(
            search.query.clone(),
            Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
        ),
        Span::styled("\u{2588}", Style::default().fg(clr().system)),
        Span::styled(
            format!(
                "  {}/{}  Enter next · Shift+Enter prev · Esc close",
                selected, count
            ),
            Style::default().fg(clr().dim),
        ),
    ]);
    let widget = if let Some(hit) = search.matches.get(search.selected) {
        let display = fit_display_text(&hit.preview, (area.width as usize).saturating_sub(4));
        Paragraph::new(vec![
            search_line,
            Line::from(vec![
                Span::styled("\u{276F} ", Style::default().fg(clr().success)),
                Span::raw(display),
            ]),
        ])
    } else if search.query.is_empty() {
        Paragraph::new(vec![
            search_line,
            Line::from(Span::styled(
                "  type to search current conversation",
                Style::default().fg(clr().dim),
            )),
        ])
    } else {
        Paragraph::new(vec![
            search_line,
            Line::from(Span::styled(
                "  (no match)",
                Style::default()
                    .fg(clr().error)
                    .add_modifier(Modifier::ITALIC),
            )),
        ])
    };
    f.render_widget(widget, area);
    let cursor_x = area.x + 6 + search.query.width() as u16;
    f.set_cursor_position((cursor_x.min(area.right().saturating_sub(1)), area.y));
}

fn render_history_search(f: &mut Frame, hs: &HistorySearch, area: Rect) {
    let search_line = Line::from(vec![
        Span::styled("search: ", Style::default().fg(clr().dim)),
        Span::styled(
            hs.query.clone(),
            Style::default().fg(clr().text).add_modifier(Modifier::BOLD),
        ),
        Span::styled("\u{2588}", Style::default().fg(clr().system)),
    ]);
    let widget = if hs.matched_text.is_empty() && !hs.query.is_empty() {
        Paragraph::new(vec![
            search_line,
            Line::from(Span::styled(
                "  (no match)",
                Style::default()
                    .fg(clr().error)
                    .add_modifier(Modifier::ITALIC),
            )),
        ])
    } else if !hs.matched_text.is_empty() {
        let display = fit_display_text(&hs.matched_text, (area.width as usize).saturating_sub(4));
        Paragraph::new(vec![
            search_line,
            Line::from(vec![
                Span::styled("\u{276F} ", Style::default().fg(clr().success)),
                Span::raw(display),
            ]),
        ])
    } else {
        Paragraph::new(search_line)
    };
    f.render_widget(widget, area);
    let cursor_x = area.x + 8 + hs.query.width() as u16;
    f.set_cursor_position((cursor_x.min(area.right().saturating_sub(1)), area.y));
}

fn input_border_color(app: &App) -> Color {
    if app.is_streaming {
        if (app.frame / 8).is_multiple_of(2) {
            // Defer the "off" half of the streaming pulse to the active theme
            // so it stays visible in light mode (the previous mid-gray
            // disappeared against a white terminal background).
            clr().border
        } else {
            Color::Rgb(215, 149, 117)
        }
    } else if app.config.tui.vim_mode && app.vim_normal {
        clr().system
    } else if app.input.starts_with('/') {
        clr().accent
    } else {
        clr().border
    }
}

/// Stateless scroll offset that always keeps the cursor row visible.
/// When the cursor sits past the visible window, pin it to the last row.
fn input_scroll(app: &App, visible: u16) -> u16 {
    // Iterate the chars-before-cursor once instead of `collect`-ing into a
    // temporary String. The collect path allocated O(cursor_position) per
    // render and was a hot spot for large pastes.
    let cursor_line = app
        .input
        .chars()
        .take(app.cursor)
        .filter(|c| *c == '\n')
        .count() as u16;
    cursor_line.saturating_sub(visible.saturating_sub(1))
}

fn render_input_content(f: &mut Frame, app: &App, area: Rect) {
    if auth_setup_active(app) {
        f.render_widget(
            Paragraph::new(Span::styled(
                "  Complete the setup dialog",
                Style::default().fg(clr().dim),
            )),
            area,
        );
        return;
    }
    if app.input.is_empty() {
        let tip = if !app.is_streaming && app.messages.len() <= 2 {
            "\n  Shift+Enter inserts a new line"
        } else {
            ""
        };
        f.render_widget(
            Paragraph::new(Span::styled(
                format!("  Write a prompt{}", tip),
                Style::default().fg(clr().dim),
            )),
            area,
        );
    } else {
        let scroll = input_scroll(app, area.height) as usize;
        let visible = area.height as usize;
        let cursor_line = cursor_line_index(app);
        let content_width = area.width.saturating_sub(2) as usize;
        let selection = app.input_selection_range();
        let display_lines: Vec<Line<'static>> = app
            .input
            .split('\n')
            .enumerate()
            .scan(0usize, |line_start, (i, line)| {
                let start = *line_start;
                *line_start = line_start.saturating_add(line.chars().count() + 1);
                Some((i, start, line))
            })
            .skip(scroll)
            .take(visible)
            .map(|(i, line_start, line)| {
                let hscroll = if i == cursor_line {
                    let col = cursor_col_width(app);
                    horizontal_scroll(col, content_width)
                } else {
                    0
                };
                input_line_with_selection(line, line_start, hscroll, selection, i == 0)
            })
            .collect();
        f.render_widget(Paragraph::new(display_lines), area);
    }
}

fn input_line_with_selection(
    line: &str,
    line_start: usize,
    hscroll: usize,
    selection: Option<(usize, usize)>,
    first_line: bool,
) -> Line<'static> {
    let mut spans = vec![Span::styled("  ", Style::default().fg(clr().dim))];
    let mut skipped = 0usize;
    let mut selected_run = None;
    let mut run = String::new();

    for (local_idx, ch) in line.chars().enumerate() {
        let width = ch.width().unwrap_or(0);
        if skipped + width <= hscroll {
            skipped += width;
            continue;
        }
        let selected = selection
            .map(|(start, end)| {
                let global_idx = line_start + local_idx;
                global_idx >= start && global_idx < end
            })
            .unwrap_or(false);
        push_input_selection_char(&mut spans, &mut run, &mut selected_run, selected, ch);
    }
    flush_input_selection_run(&mut spans, &mut run, selected_run);

    if !first_line && spans.len() == 1 {
        // Keep blank continuation lines at the same indentation as non-blank
        // ones. The prefix span above already owns the visual padding.
    }
    Line::from(spans)
}

fn push_input_selection_char(
    spans: &mut Vec<Span<'static>>,
    run: &mut String,
    selected_run: &mut Option<bool>,
    selected: bool,
    ch: char,
) {
    if selected_run.is_some_and(|active| active != selected) {
        flush_input_selection_run(spans, run, *selected_run);
        *selected_run = Some(selected);
    }
    if selected_run.is_none() {
        *selected_run = Some(selected);
    }
    run.push(ch);
}

fn flush_input_selection_run(
    spans: &mut Vec<Span<'static>>,
    run: &mut String,
    selected_run: Option<bool>,
) {
    if run.is_empty() {
        return;
    }
    let text = std::mem::take(run);
    let style = if selected_run.unwrap_or(false) {
        Style::default().fg(clr().text).bg(Color::Rgb(38, 79, 120))
    } else {
        Style::default().fg(clr().text)
    };
    spans.push(Span::styled(text, style));
}

fn render_input_cursor(f: &mut Frame, app: &App, area: Rect) {
    if auth_setup_active(app) {
        return;
    }
    // Walk the chars-before-cursor once and accumulate both the line index
    // and the running column width. Avoids the previous O(cursor) String
    // allocation that fired every frame.
    let (cursor_line_usize, col_width) = walk_cursor_position(&app.input, app.cursor);
    let cursor_line = cursor_line_usize.min(u16::MAX as usize) as u16;
    // Inner content area has borders trimmed (top+bottom => height - 2).
    let visible = area.height.saturating_sub(2);
    let scroll = input_scroll(app, visible);
    let content_width = area.width.saturating_sub(4) as usize;
    let hscroll = horizontal_scroll(col_width, content_width);
    let visible_col = col_width.saturating_sub(hscroll);
    let cursor_x = area.x + 3 + visible_col.min(u16::MAX as usize) as u16;
    let cursor_y = area.y
        + 1
        + cursor_line
            .saturating_sub(scroll)
            .min(visible.saturating_sub(1));
    f.set_cursor_position((cursor_x.min(area.right().saturating_sub(1)), cursor_y));
}

/// Single pass over the chars before the cursor that returns both the line
/// index (number of `\n` seen) and the display-width column on the current
/// line. Hoisted out so cursor placement and column-aware horizontal scroll
/// share one allocation-free walk instead of each running their own — the
/// previous code allocated a fresh `String` of length `cursor` per render,
/// which dominated the input-render cost on large pastes.
fn walk_cursor_position(input: &str, cursor: usize) -> (usize, usize) {
    let mut line_index = 0usize;
    let mut col_width = 0usize;
    for ch in input.chars().take(cursor) {
        if ch == '\n' {
            line_index += 1;
            col_width = 0;
        } else {
            col_width += ch.width().unwrap_or(0);
        }
    }
    (line_index, col_width)
}

fn auth_setup_active(app: &App) -> bool {
    app.pending_base_url.is_some() || app.pending_api_key.is_some()
}

fn cursor_line_index(app: &App) -> usize {
    app.input
        .chars()
        .take(app.cursor)
        .filter(|c| *c == '\n')
        .count()
}

fn cursor_col_width(app: &App) -> usize {
    // Equivalent to `app.input[..cursor].split('\n').last().width()` but
    // without allocating an intermediate String. Resets the running width
    // every time we cross a newline, so the final value is the display width
    // of the partial line that hosts the cursor.
    walk_cursor_position(&app.input, app.cursor).1
}

fn horizontal_scroll(cursor_col: usize, visible_cols: usize) -> usize {
    if visible_cols == 0 || cursor_col < visible_cols {
        0
    } else {
        cursor_col - visible_cols + 1
    }
}

fn fit_display_text(text: &str, max_width: usize) -> String {
    if text.width() <= max_width {
        return text.to_string();
    }
    if max_width == 0 {
        return String::new();
    }
    if max_width == 1 {
        return "\u{2026}".to_string();
    }

    let mut out = String::new();
    let mut used = 1usize;
    for ch in text.chars() {
        let width = ch.width().unwrap_or(0);
        if used + width > max_width {
            break;
        }
        out.push(ch);
        used += width;
    }
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod prompt_pet_tests {
    use super::{input_line_with_selection, prompt_pet_area};
    use ratatui::layout::Rect;
    use ratatui::style::Color;

    #[test]
    fn prompt_pet_area_uses_input_top_border() {
        let area = Rect::new(0, 40, 120, 3);
        let pet = prompt_pet_area(area, 11).expect("wide input should fit pet");
        assert_eq!(pet.x, 107);
        assert_eq!(pet.y, 40);
        assert_eq!(pet.width, 11);
        assert_eq!(pet.height, 1);
    }

    #[test]
    fn prompt_pet_area_skips_tight_inputs() {
        assert!(prompt_pet_area(Rect::new(0, 0, 24, 3), 11).is_none());
        assert!(prompt_pet_area(Rect::new(0, 0, 80, 2), 11).is_none());
    }

    #[test]
    fn input_selection_highlights_selected_middle_range() {
        let line = input_line_with_selection("hello world", 0, 0, Some((2, 7)), true);

        assert_eq!(line.spans[0].content.as_ref(), "  ");
        assert_eq!(line.spans[1].content.as_ref(), "he");
        assert_eq!(line.spans[2].content.as_ref(), "llo w");
        assert_eq!(line.spans[2].style.bg, Some(Color::Rgb(38, 79, 120)));
        assert_eq!(line.spans[3].content.as_ref(), "orld");
    }
}

#[cfg(test)]
mod walk_cursor_tests {
    use super::walk_cursor_position;

    /// ASCII single line: line stays at 0, column width matches char count.
    #[test]
    fn single_line_ascii_counts_columns_one_per_char() {
        assert_eq!(walk_cursor_position("hello world", 5), (0, 5));
        assert_eq!(walk_cursor_position("hello world", 11), (0, 11));
    }

    /// Each `\n` bumps the line counter and resets the running width — so
    /// after the second newline the column starts over from the next char.
    #[test]
    fn newlines_reset_running_column_width() {
        // "abc\nde\nfg" — cursor after final 'g' = char index 9
        assert_eq!(walk_cursor_position("abc\nde\nfg", 9), (2, 2));
        // Cursor right after a newline lands at column 0 on the next line.
        assert_eq!(walk_cursor_position("abc\n", 4), (1, 0));
    }

    /// Regression: CJK characters report `width() == 2`, so the column has
    /// to advance by 2 per glyph for cursor placement to land where the
    /// terminal actually drew the glyph.
    #[test]
    fn cjk_glyphs_count_as_two_columns() {
        // "안녕" — 2 chars, each width 2.
        assert_eq!(walk_cursor_position("안녕", 2), (0, 4));
        assert_eq!(walk_cursor_position("a안b", 3), (0, 4));
    }

    /// Cursor index past the end is silently clamped by `take(cursor)` —
    /// the iterator just stops, so the function returns whatever the full
    /// string yielded. Lets callers be sloppy about the cursor invariant
    /// without panicking mid-render.
    #[test]
    fn cursor_past_end_walks_full_string() {
        assert_eq!(walk_cursor_position("abc", 99), (0, 3));
    }
}
