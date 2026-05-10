---
name: tui-ratatui
description: TUI development patterns with ratatui + crossterm for code-cli. Layout, widgets, events, rendering, performance.
trigger: code-change
---

# TUI Development Patterns (ratatui + crossterm)

## Core Architecture

### Event Loop Pattern
```rust
// code-cli uses a dedicated event thread + main render thread
// Event thread: crossterm events → mpsc channel
// Main thread: poll channel → update state → render

loop {
    // 1. Poll events (non-blocking)
    if let Ok(event) = event_rx.try_recv() {
        handle_event(&mut app, event);
    }

    // 2. Poll async results (turn loop responses)
    if let Ok(turn_event) = turn_rx.try_recv() {
        handle_turn_event(&mut app, turn_event);
    }

    // 3. Render (only if state changed — dirty flag pattern)
    if app.needs_redraw {
        terminal.draw(|f| render(f, &app))?;
        app.needs_redraw = false;
    }
}
```

### State Management
```rust
// All TUI state in one struct — easy to reason about
pub struct App {
    // Input state
    input: String,
    cursor_pos: usize,

    // Display state
    messages: Vec<Message>,
    scroll_offset: u16,
    auto_scroll: bool,

    // UI state
    mode: AppMode,
    needs_redraw: bool,

    // Tool state
    active_tool: Option<ActiveTool>,
    permission_dialog: Option<PermissionRequest>,
}
```

## Layout Patterns

### Constraint-based layout (like original Claude Code)
```rust
// Main layout: vertical split
let chunks = Layout::default()
    .direction(Direction::Vertical)
    .constraints([
        Constraint::Length(1),      // Status bar (top)
        Constraint::Min(1),         // Messages area (fills remaining)
        Constraint::Length(3),      // Input box (bottom, fixed height)
    ])
    .split(f.area());

// Status bar: horizontal split
let status_chunks = Layout::default()
    .direction(Direction::Horizontal)
    .constraints([
        Constraint::Percentage(50), // Left: model info
        Constraint::Percentage(50), // Right: token count
    ])
    .split(chunks[0]);
```

### Dynamic height calculation
```rust
// Calculate content height for proper scrolling
fn calculate_content_height(messages: &[Message], width: u16) -> u16 {
    messages.iter()
        .map(|msg| {
            // Account for line wrapping at terminal width
            let lines = textwrap::wrap(&msg.content, width as usize);
            lines.len() as u16
        })
        .sum()
}
```

## Widget Patterns

### Custom widget implementation
```rust
// Always implement Widget for composability
struct MessageWidget<'a> {
    message: &'a Message,
    highlighted: bool,
}

impl<'a> Widget for MessageWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // 1. Calculate layout within the area
        // 2. Write styled text to buffer
        // 3. Handle overflow/truncation
    }
}
```

### Styled text with Spans
```rust
// Build rich text with Line and Span
let line = Line::from(vec![
    Span::styled("assistant", Style::default().fg(Color::Rgb(217, 119, 58))),
    Span::raw(" > "),
    Span::styled(&content, Style::default().fg(Color::White)),
]);

// For code blocks with syntax highlighting
let highlighted = highlight_code(code, language);
let lines: Vec<Line> = highlighted.into_iter()
    .map(|tokens| {
        Line::from(tokens.into_iter()
            .map(|(style, text)| Span::styled(text, style))
            .collect::<Vec<_>>())
    })
    .collect();
```

## Color System (matching original Claude Code)

### Theme colors
```rust
// Original Claude Code color palette
const ASSISTANT_BADGE_BG: Color = Color::Rgb(217, 119, 58);  // Orange
const USER_BADGE_BG: Color = Color::Rgb(110, 110, 110);       // Gray
const TOOL_HEADER_FG: Color = Color::Rgb(180, 180, 180);      // Light gray
const ERROR_FG: Color = Color::Rgb(255, 100, 100);            // Red
const SUCCESS_FG: Color = Color::Rgb(100, 255, 100);          // Green
const DIM_FG: Color = Color::Rgb(128, 128, 128);              // Dim gray
const BORDER_FG: Color = Color::Rgb(80, 80, 80);              // Dark gray border
const INPUT_BORDER_ACTIVE: Color = Color::Rgb(110, 110, 110); // Active input border

// Diff colors (Edit tool)
const DIFF_ADD_BG: Color = Color::Rgb(30, 60, 30);   // Dark green background
const DIFF_DEL_BG: Color = Color::Rgb(60, 30, 30);   // Dark red background
```

### Apply styles consistently
```rust
// Helper for consistent styling
fn badge_style(role: &str) -> Style {
    match role {
        "assistant" => Style::default().bg(ASSISTANT_BADGE_BG).fg(Color::White).bold(),
        "user" => Style::default().bg(USER_BADGE_BG).fg(Color::White).bold(),
        _ => Style::default(),
    }
}
```

## Event Handling

### Key event processing order
```rust
fn handle_key_event(app: &mut App, key: KeyEvent) -> Action {
    // 1. Permission dialog takes priority (modal)
    if app.permission_dialog.is_some() {
        return handle_permission_key(app, key);
    }

    // 2. Check vim mode bindings
    if app.vim_mode {
        if let Some(action) = handle_vim_key(app, key) {
            return action;
        }
    }

    // 3. Global shortcuts (Ctrl+C, Ctrl+D, etc.)
    match (key.modifiers, key.code) {
        (KeyModifiers::CONTROL, KeyCode::Char('c')) => Action::Interrupt,
        (KeyModifiers::CONTROL, KeyCode::Char('d')) => Action::Quit,
        _ => {}
    }

    // 4. Mode-specific handling
    match app.mode {
        AppMode::Normal => handle_normal_key(app, key),
        AppMode::Insert => handle_insert_key(app, key),
        AppMode::Scrolling => handle_scroll_key(app, key),
    }
}
```

### Mouse event handling
```rust
fn handle_mouse_event(app: &mut App, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            app.scroll_up(3);
            app.auto_scroll = false; // User scrolled manually
        }
        MouseEventKind::ScrollDown => {
            app.scroll_down(3);
            // Re-enable auto-scroll if at bottom
            if app.is_at_bottom() {
                app.auto_scroll = true;
            }
        }
        _ => {}
    }
}
```

## Rendering Performance

### Dirty flag pattern — only redraw when state changes
```rust
impl App {
    fn set_dirty(&mut self) {
        self.needs_redraw = true;
    }

    fn add_message(&mut self, msg: Message) {
        self.messages.push(msg);
        self.set_dirty(); // Mark for redraw
    }
}
```

### Minimize allocations in render()
```rust
// BAD: allocating strings every frame
fn render(f: &mut Frame, app: &App) {
    let text = format!("Messages: {}", app.messages.len()); // allocation every frame
}

// GOOD: pre-compute or use references
fn render(f: &mut Frame, app: &App) {
    // Use Span::raw with &str — zero allocation
    let count = app.messages.len();
    // Only format when needed, cache if possible
}
```

### Viewport rendering — only render visible content
```rust
fn render_messages(f: &mut Frame, app: &App, area: Rect) {
    let visible_height = area.height as usize;
    let total = app.messages.len();
    let start = app.scroll_offset;
    let end = (start + visible_height).min(total);

    // Only process messages in the visible range
    for (i, msg) in app.messages[start..end].iter().enumerate() {
        render_message(f, msg, area, i as u16);
    }
}
```

## Scroll System

### Auto-scroll with manual override
```rust
impl App {
    fn scroll_to_bottom(&mut self) {
        let content_height = self.calculate_content_height();
        let visible_height = self.viewport_height;
        self.scroll_offset = content_height.saturating_sub(visible_height);
        self.auto_scroll = true;
    }

    fn on_new_content(&mut self) {
        if self.auto_scroll {
            self.scroll_to_bottom();
        }
        self.set_dirty();
    }

    fn is_at_bottom(&self) -> bool {
        let content_height = self.calculate_content_height();
        let visible_height = self.viewport_height;
        self.scroll_offset >= content_height.saturating_sub(visible_height)
    }
}
```

## Markdown Rendering

### Streaming-safe markdown
```rust
// Problem: markdown arrives token-by-token during streaming
// Solution: re-parse only when tokens change, cache stable prefix

struct MarkdownRenderer {
    raw_text: String,
    rendered_lines: Vec<Line<'static>>,
    last_stable_len: usize, // cache invalidation point
}

impl MarkdownRenderer {
    fn append(&mut self, token: &str) {
        self.raw_text.push_str(token);
        // Only re-render from last stable point
        self.rerender_from(self.last_stable_len);
    }
}
```

## Input Box Pattern (matching original Claude Code)

### Bordered input with cursor
```rust
fn render_input(f: &mut Frame, app: &App, area: Rect) {
    let border_color = if app.is_processing {
        BORDER_FG
    } else {
        INPUT_BORDER_ACTIVE
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .title(Span::styled(" > ", Style::default().fg(Color::White)));

    let input = Paragraph::new(app.input.as_str())
        .block(block);

    f.render_widget(input, area);

    // Place cursor
    if !app.is_processing {
        f.set_cursor_position((
            area.x + 1 + app.cursor_pos as u16,
            area.y + 1,
        ));
    }
}
```

## Testing TUI Components

### Test rendering output
```rust
#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn renders_message_correctly() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        let app = App::with_test_data();
        terminal.draw(|f| render(f, &app)).unwrap();

        // Assert buffer contents
        let buffer = terminal.backend().buffer();
        assert!(buffer_contains(buffer, "assistant"));
    }
}
```
