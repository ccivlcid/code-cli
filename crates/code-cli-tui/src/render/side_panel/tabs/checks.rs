//! Checks tab body — recent verification commands and their statuses.

use ratatui::text::Line;

use crate::App;

use super::super::i18n::ws_t;
use super::super::widgets::{check_line, check_summary_line, dim_line, push_header};

pub(in crate::render::side_panel) fn check_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::with_capacity(4 + app.workspace.checks.len().min(16));
    push_header(&mut lines, ws_t(app, "validation_checks"));
    if app.workspace.checks.is_empty() {
        lines.push(dim_line(ws_t(app, "no_check_commands"), width));
        lines.push(Line::default());
        lines.push(dim_line(ws_t(app, "tracked_checks"), width));
        return lines;
    }

    lines.push(check_summary_line(app, width));
    lines.push(Line::default());
    for check in app.workspace.checks.iter().rev().take(16) {
        lines.push(check_line(check, width));
    }
    lines
}
