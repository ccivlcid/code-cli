//! Tool output viewer overlay (Ctrl+T).

use super::super::mouse::copy_to_clipboard;
use super::shared::handle_workspace_key;
use crate::{App, Toast};
use crossterm::event::{KeyCode, KeyModifiers};

pub(crate) fn handle_key_tool_output_viewer(app: &mut App, key: crossterm::event::KeyEvent) {
    if handle_workspace_key(app, key) {
        return;
    }
    if app.overlays.tool_output_viewer.is_none() {
        return;
    }
    if handle_viewer_command(app, key) {
        return;
    }
    if handle_viewer_scroll(app, key.code) {
        return;
    }
    handle_viewer_search(app, key);
}

fn handle_viewer_command(app: &mut App, key: crossterm::event::KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.overlays.tool_output_viewer = None,
        KeyCode::Char('?') => app.overlays.help_visible = true,
        KeyCode::Up => select_tool_output(app, -1),
        KeyCode::Down => select_tool_output(app, 1),
        KeyCode::Char('e') if key.modifiers == KeyModifiers::CONTROL => toggle_error_only(app),
        KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => {
            copy_current_tool_output(app)
        }
        KeyCode::Char('s') if key.modifiers == KeyModifiers::CONTROL => {
            save_current_tool_output(app)
        }
        _ => return false,
    }
    true
}

fn handle_viewer_scroll(app: &mut App, code: KeyCode) -> bool {
    let Some(viewer) = &mut app.overlays.tool_output_viewer else {
        return false;
    };
    match code {
        KeyCode::PageUp => viewer.scroll = viewer.scroll.saturating_sub(12),
        KeyCode::PageDown => viewer.scroll = viewer.scroll.saturating_add(12),
        KeyCode::Home => viewer.scroll = 0,
        KeyCode::End => viewer.scroll = u16::MAX,
        _ => return false,
    }
    true
}

fn handle_viewer_search(app: &mut App, key: crossterm::event::KeyEvent) {
    let consumed = match key.code {
        KeyCode::Backspace => {
            if let Some(viewer) = &mut app.overlays.tool_output_viewer {
                viewer.search.pop();
            }
            true
        }
        KeyCode::Char(c) if key.modifiers == KeyModifiers::NONE && !c.is_control() => {
            if let Some(viewer) = &mut app.overlays.tool_output_viewer {
                viewer.search.push(c);
            }
            true
        }
        _ => false,
    };
    if consumed {
        set_current_tool_scroll_to_match(app);
        ensure_tool_selection_matches_filter(app);
    }
}

fn toggle_error_only(app: &mut App) {
    if let Some(viewer) = &mut app.overlays.tool_output_viewer {
        viewer.error_only = !viewer.error_only;
        viewer.scroll = 0;
    }
    ensure_tool_selection_matches_filter(app);
}

fn select_tool_output(app: &mut App, delta: isize) {
    let matches = matching_tool_output_indices(app);
    let Some(viewer) = &mut app.overlays.tool_output_viewer else {
        return;
    };
    if matches.is_empty() {
        return;
    }
    let current = matches
        .iter()
        .position(|idx| *idx == viewer.selected)
        .unwrap_or(0);
    let next = if delta.is_negative() {
        current.checked_sub(1).unwrap_or(matches.len() - 1)
    } else {
        (current + 1) % matches.len()
    };
    viewer.selected = matches[next];
    viewer.scroll = first_matching_line(&app.tool_outputs[viewer.selected].content, &viewer.search)
        .unwrap_or(0);
}

fn ensure_tool_selection_matches_filter(app: &mut App) {
    let matches = matching_tool_output_indices(app);
    let Some(viewer) = &mut app.overlays.tool_output_viewer else {
        return;
    };
    if matches.is_empty() {
        return;
    }
    if !matches.contains(&viewer.selected) {
        viewer.selected = matches[0];
    }
}

fn matching_tool_output_indices(app: &App) -> Vec<usize> {
    let Some(viewer) = &app.overlays.tool_output_viewer else {
        return Vec::new();
    };
    let needle = viewer.search.to_lowercase();
    app.tool_outputs
        .iter()
        .enumerate()
        .filter_map(|(idx, output)| {
            if viewer.error_only && !output.is_error {
                return None;
            }
            if !needle.is_empty()
                && !output.name.to_lowercase().contains(&needle)
                && !output.summary.to_lowercase().contains(&needle)
                && !output.content.to_lowercase().contains(&needle)
            {
                return None;
            }
            Some(idx)
        })
        .collect()
}

fn first_matching_tool_line(app: &App) -> Option<u16> {
    let viewer = app.overlays.tool_output_viewer.as_ref()?;
    let output = app.tool_outputs.get(viewer.selected)?;
    first_matching_line(&output.content, &viewer.search)
}

fn set_current_tool_scroll_to_match(app: &mut App) {
    let scroll = first_matching_tool_line(app).unwrap_or(0);
    if let Some(viewer) = &mut app.overlays.tool_output_viewer {
        viewer.scroll = scroll;
    }
}

fn first_matching_line(content: &str, query: &str) -> Option<u16> {
    if query.is_empty() {
        return Some(0);
    }
    let needle = query.to_lowercase();
    content
        .lines()
        .position(|line| line.to_lowercase().contains(&needle))
        .map(|line| line.min(u16::MAX as usize) as u16)
}

fn copy_current_tool_output(app: &mut App) {
    let Some(viewer) = &app.overlays.tool_output_viewer else {
        return;
    };
    let selected = viewer.selected;
    let matches = matching_tool_output_indices(app);
    if matches.is_empty() || !matches.contains(&selected) {
        app.toast = Some(Toast::new(
            "no matching tool output to copy".to_string(),
            std::time::Duration::from_secs(3),
        ));
        return;
    }
    let Some(output) = app.tool_outputs.get(selected) else {
        return;
    };
    app.toast = Some(match copy_to_clipboard(&output.content) {
        Ok(()) => Toast::info(format!("copied {} chars", output.char_count)),
        Err(e) => Toast::error(format!("copy failed: {}", e)),
    });
}

fn save_current_tool_output(app: &mut App) {
    let Some(viewer) = &app.overlays.tool_output_viewer else {
        return;
    };
    let selected = viewer.selected;
    let matches = matching_tool_output_indices(app);
    if matches.is_empty() || !matches.contains(&selected) {
        app.toast = Some(Toast::new(
            "no matching tool output to save".to_string(),
            std::time::Duration::from_secs(3),
        ));
        return;
    }
    let Some(output) = app.tool_outputs.get(selected) else {
        return;
    };
    let dir = std::path::Path::new(&app.cwd)
        .join(".code-cli")
        .join("tool-outputs");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        app.toast = Some(Toast::error(format!("failed to create output dir: {}", e)));
        return;
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("{}-{}.txt", ts, sanitize_filename(&output.name));
    let path = dir.join(filename);
    match std::fs::write(&path, &output.content) {
        Ok(()) => {
            app.toast = Some(Toast::info(format!("saved {}", path.display())));
        }
        Err(e) => {
            app.toast = Some(Toast::error(format!("failed to save output: {}", e)));
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    sanitized.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_matching_line_finds_case_insensitive_line() {
        assert_eq!(first_matching_line("alpha\nBeta\ncharlie", "bet"), Some(1));
    }

    #[test]
    fn sanitize_filename_keeps_safe_ascii() {
        assert_eq!(sanitize_filename("Bash Tool!"), "bash-tool");
    }
}
