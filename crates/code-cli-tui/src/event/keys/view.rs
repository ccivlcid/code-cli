//! Key handling for the `/view` overlay.
//!
//! Two input modes share one viewer state:
//! - Normal: scroll/quit/enter-search.
//! - Search-active: typing edits the query; Enter commits, Esc discards.

use crate::App;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(crate) fn handle_key_file_viewer(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &app.overlays.file_viewer else {
        return;
    };
    if viewer.search_active {
        handle_search_input(app, key);
    } else {
        handle_normal(app, key);
    }
}

fn handle_normal(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &mut app.overlays.file_viewer else {
        return;
    };
    let total = viewer.lines.len();
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => app.overlays.file_viewer = None,
        KeyCode::Up | KeyCode::Char('k') => {
            viewer.scroll = viewer.scroll.saturating_sub(1);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            viewer.scroll = clamp_scroll(viewer.scroll.saturating_add(1), total);
        }
        KeyCode::PageUp => {
            viewer.scroll = viewer.scroll.saturating_sub(20);
        }
        KeyCode::PageDown | KeyCode::Char(' ') => {
            viewer.scroll = clamp_scroll(viewer.scroll.saturating_add(20), total);
        }
        KeyCode::Home | KeyCode::Char('g') => viewer.scroll = 0,
        KeyCode::End | KeyCode::Char('G') => {
            viewer.scroll = clamp_scroll(u16::MAX, total);
        }
        KeyCode::Char('/') => {
            viewer.search_active = true;
            viewer.search.clear();
        }
        KeyCode::Char('n') if key.modifiers == KeyModifiers::NONE => {
            jump_to_match(viewer, true);
        }
        KeyCode::Char('N') | KeyCode::Char('n') if key.modifiers == KeyModifiers::SHIFT => {
            jump_to_match(viewer, false);
        }
        KeyCode::Char('c') if !viewer.search.is_empty() => {
            viewer.search.clear();
        }
        _ => {}
    }
}

fn handle_search_input(app: &mut App, key: KeyEvent) {
    let Some(viewer) = &mut app.overlays.file_viewer else {
        return;
    };
    match key.code {
        KeyCode::Esc => {
            viewer.search_active = false;
            viewer.search.clear();
        }
        KeyCode::Enter => {
            viewer.search_active = false;
            jump_to_match(viewer, true);
        }
        KeyCode::Backspace => {
            viewer.search.pop();
        }
        KeyCode::Char(c) if !c.is_control() => {
            viewer.search.push(c);
        }
        _ => {}
    }
}

/// Move `scroll` so the next (or previous, if `forward` is false) line that
/// contains the search query is visible at the top of the body. Wraps around
/// at file boundaries so the user can keep pressing `n` to walk the matches.
fn jump_to_match(viewer: &mut crate::FileViewer, forward: bool) {
    if viewer.search.is_empty() {
        return;
    }
    let needle = viewer.search.to_lowercase();
    let total = viewer.lines.len();
    if total == 0 {
        return;
    }
    let start = viewer.scroll as usize;
    let order: Box<dyn Iterator<Item = usize>> = if forward {
        Box::new((start + 1..total).chain(0..=start))
    } else {
        Box::new((0..start).rev().chain((start..total).rev()))
    };
    for idx in order {
        if viewer.lines[idx].to_lowercase().contains(&needle) {
            viewer.scroll = idx.min(u16::MAX as usize) as u16;
            return;
        }
    }
}

fn clamp_scroll(target: u16, total: usize) -> u16 {
    if total == 0 {
        return 0;
    }
    let cap = (total - 1).min(u16::MAX as usize) as u16;
    target.min(cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileViewer;

    fn sample_viewer(lines: Vec<&str>) -> FileViewer {
        FileViewer {
            display_path: "test.txt".into(),
            lines: lines.into_iter().map(String::from).collect(),
            truncated: false,
            scroll: 0,
            search: String::new(),
            search_active: false,
        }
    }

    #[test]
    fn jump_to_match_moves_to_first_hit_after_current_cursor() {
        let mut v = sample_viewer(vec!["alpha", "beta", "gamma", "BETA again"]);
        v.search = "beta".into();
        jump_to_match(&mut v, true);
        assert_eq!(v.scroll, 1);
        jump_to_match(&mut v, true);
        assert_eq!(v.scroll, 3);
    }

    #[test]
    fn jump_to_match_wraps_around_when_no_following_hit() {
        let mut v = sample_viewer(vec!["alpha", "match-me", "tail"]);
        v.scroll = 2;
        v.search = "match".into();
        jump_to_match(&mut v, true);
        assert_eq!(v.scroll, 1, "should wrap back to earlier match");
    }

    #[test]
    fn jump_to_match_backwards_finds_previous_hit() {
        let mut v = sample_viewer(vec!["match-1", "noise", "noise", "match-2"]);
        v.scroll = 3;
        v.search = "match".into();
        jump_to_match(&mut v, false);
        assert_eq!(v.scroll, 0);
    }

    #[test]
    fn clamp_scroll_keeps_cursor_within_bounds() {
        assert_eq!(clamp_scroll(100, 10), 9);
        assert_eq!(clamp_scroll(0, 0), 0);
    }
}
