//! `/changes` — open the AI file-change overlay.
//!
//! Displays native Edit/Write journal entries plus best-effort diffs for
//! external workspace changes detected after a turn. Read-only; `/undo`
//! remains journal-backed.

use crate::*;

pub(super) fn cmd_changes(app: &mut App) {
    app.open_changes_viewer();
}
