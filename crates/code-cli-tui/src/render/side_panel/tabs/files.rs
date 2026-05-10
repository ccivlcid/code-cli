//! Files tab body — paginated list of recent file activity.

use ratatui::text::Line;

use crate::App;

use super::super::i18n::ws_t;
use super::super::widgets::{dim_line, file_line, file_summary_line, push_header};

pub(in crate::render::side_panel) fn file_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let visible_files = app.workspace.file_activity.len().min(24);
    let mut lines = Vec::with_capacity(3 + visible_files * 2);
    push_header(&mut lines, ws_t(app, "file_operations"));
    if app.workspace.file_activity.is_empty() {
        lines.push(dim_line(ws_t(app, "no_file_operations"), width));
        return lines;
    }

    lines.push(file_summary_line(app, width));
    lines.push(Line::default());
    for file in app.workspace.file_activity.iter().rev().take(24) {
        lines.push(file_line(file, width));
        if let Some(preview) = &file.preview {
            lines.push(dim_line(&format!("  {}", preview), width));
        }
    }
    lines
}
