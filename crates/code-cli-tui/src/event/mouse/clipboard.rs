//! Drag-to-select copy + OSC 52 / native clipboard backends.
//!
//! Reads glyphs straight out of the rendered terminal buffer so what the
//! user sees is what gets copied (correct handling of scroll offset, line
//! wrap, overlays). On non-Windows platforms OSC 52 is the only backend;
//! on Windows we also try the native `Set-Clipboard` path because many
//! Windows Terminal builds disable OSC 52 by default.

use crate::{App, TextSelection};
use anyhow::Result;
use ratatui::layout::Rect;

/// Copy selected text to clipboard. Reads glyphs straight out of the
/// rendered terminal buffer so what the user sees is what gets copied,
/// including correct handling of scroll offset, line wrap, and overlays.
///
/// Column-aware: a single-row selection copies the columns between
/// start/end; multi-row uses the start col on the first row, full width on
/// inner rows, and the end col on the last row.
pub(super) fn copy_selection_to_clipboard(
    sel: &TextSelection,
    app: &App,
    messages_area: Rect,
) -> Option<Result<usize>> {
    let buf = app.last_frame_buffer.as_ref()?;
    let text = selected_text_from_buffer(sel, buf, messages_area)?;
    let count = text.chars().count();
    Some(copy_to_clipboard(&text).map(|()| count))
}

fn selected_text_from_buffer(
    sel: &TextSelection,
    buf: &ratatui::buffer::Buffer,
    messages_area: Rect,
) -> Option<String> {
    if messages_area.width == 0 || messages_area.height == 0 {
        return None;
    }

    let min_row = sel.min_row().max(messages_area.y);
    let max_row = sel.max_row().min(messages_area.bottom().saturating_sub(1));
    if min_row > max_row {
        return None;
    }

    let row_right = messages_area.right();
    let mut text = String::new();

    if min_row == max_row {
        let (a, b) = (sel.start_col, sel.end_col);
        let l = a.min(b);
        let r = a.max(b);
        text.push_str(&read_row_range(
            buf,
            min_row,
            l,
            r,
            messages_area.x,
            row_right,
        ));
    } else {
        let (top_col, bot_col) = sel.anchor_cols();
        text.push_str(&read_row_range(
            buf,
            min_row,
            top_col,
            row_right,
            messages_area.x,
            row_right,
        ));
        for row in (min_row + 1)..max_row {
            text.push('\n');
            text.push_str(&read_row_range(
                buf,
                row,
                messages_area.x,
                row_right,
                messages_area.x,
                row_right,
            ));
        }
        text.push('\n');
        text.push_str(&read_row_range(
            buf,
            max_row,
            messages_area.x,
            bot_col,
            messages_area.x,
            row_right,
        ));
    }

    if text.trim().is_empty() {
        return None;
    }
    Some(text)
}

/// Read glyphs from `buf` on `row` within `[left, right)`, clamped to the
/// buffer area, and trim trailing fill spaces.
fn read_row_range(
    buf: &ratatui::buffer::Buffer,
    row: u16,
    left: u16,
    right: u16,
    area_left: u16,
    area_right: u16,
) -> String {
    let l = left.max(area_left);
    let r = right.min(area_right);
    if l >= r {
        return String::new();
    }
    let mut line = String::new();
    for col in l..r {
        if let Some(cell) = buf.cell((col, row)) {
            line.push_str(cell.symbol());
        }
    }
    line.trim_end().to_string()
}

pub(in crate::event) fn copy_to_clipboard(text: &str) -> Result<()> {
    use std::io::Write;

    let mut copied = false;

    let b64 = simple_base64(text.as_bytes());
    let osc52 = format!("\x1b]52;c;{}\x07", b64);
    let osc52_sent =
        std::io::stdout().write_all(osc52.as_bytes()).is_ok() && std::io::stdout().flush().is_ok();
    #[cfg(not(target_os = "windows"))]
    if osc52_sent {
        copied = true;
    }
    #[cfg(target_os = "windows")]
    let _ = osc52_sent;

    #[cfg(target_os = "windows")]
    {
        if copy_to_windows_clipboard(text).is_ok() {
            copied = true;
        } else if let Ok(mut child) = std::process::Command::new("clip")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(stdin) = child.stdin.as_mut() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok_and(|status| status.success()) {
                copied = true;
            }
        }
    }

    if copied {
        Ok(())
    } else {
        anyhow::bail!("no clipboard backend accepted the selection")
    }
}

#[cfg(target_os = "windows")]
fn copy_to_windows_clipboard(text: &str) -> Result<()> {
    use std::io::Write;

    let mut child = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); Set-Clipboard -Value ([Console]::In.ReadToEnd())",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(text.as_bytes())?;
    }
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("Set-Clipboard exited with {}", status)
    }
}

fn simple_base64(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        result.push(CHARS[((n >> 18) & 63) as usize] as char);
        result.push(CHARS[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            result.push(CHARS[((n >> 6) & 63) as usize] as char);
        } else {
            result.push('=');
        }
        if chunk.len() > 2 {
            result.push(CHARS[(n & 63) as usize] as char);
        } else {
            result.push('=');
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{buffer::Buffer, style::Style};

    #[test]
    fn selected_text_reads_single_row_from_completed_buffer() {
        let area = Rect::new(0, 0, 20, 3);
        let mut buf = Buffer::empty(area);
        buf.set_string(0, 0, "hello world", Style::reset());
        let sel = TextSelection {
            start_row: 0,
            start_col: 0,
            end_row: 0,
            end_col: 5,
        };

        assert_eq!(
            selected_text_from_buffer(&sel, &buf, area).as_deref(),
            Some("hello")
        );
    }

    #[test]
    fn selected_text_reads_multi_row_reverse_drag() {
        let area = Rect::new(0, 0, 20, 3);
        let mut buf = Buffer::empty(area);
        buf.set_string(0, 0, "first line", Style::reset());
        buf.set_string(0, 1, "second line", Style::reset());
        let sel = TextSelection {
            start_row: 1,
            start_col: 6,
            end_row: 0,
            end_col: 5,
        };

        assert_eq!(
            selected_text_from_buffer(&sel, &buf, area).as_deref(),
            Some(" line\nsecond")
        );
    }
}
