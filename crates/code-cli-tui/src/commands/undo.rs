//! `/undo`, `/undo-turn`, `/checkpoints` — read-side counterparts to
//! `code_cli_tools::edit_journal`.
//!
//! - `/undo` pops one entry (the most recent edit).
//! - `/undo-turn` pops every entry that shares the most recent `turn_id`,
//!   so a single user submission's worth of edits can be reverted as a unit.
//! - `/checkpoints` lists journal entries grouped by user turn.
//!
//! Because the journal is per-workspace (lives at
//! `<cwd>/.code-cli/edits/journal.jsonl`), all three commands only see edits
//! made in the current project. CLI-provider mode bypasses code-cli's tool
//! pipeline entirely; users are warned about that gap on every invocation.

use std::path::PathBuf;

use code_cli_tools::edit_journal::{self, EditEntry, UndoOutcome};

use crate::*;

pub(super) fn cmd_undo(app: &mut App) {
    let Some(cwd) = current_cwd(app) else {
        app.push_system_msg("Cannot determine current workspace cwd.".to_string());
        return;
    };
    let Some(entry) = edit_journal::pop_last(&cwd) else {
        app.push_system_msg(with_cli_caveat(app, "No edits left to undo."));
        return;
    };
    let body = match edit_journal::apply_undo(&cwd, &entry) {
        Ok(UndoOutcome::Restored(p)) => format!(
            "Reverted {} to its pre-{} state ({}).",
            display_path(&p, &cwd),
            entry.op,
            short_ts(entry.ts)
        ),
        Ok(UndoOutcome::Deleted(p)) => format!(
            "Removed {} (it was created by the last {}).",
            display_path(&p, &cwd),
            entry.op
        ),
        Ok(UndoOutcome::AlreadyAbsent(p)) => format!(
            "{} is already absent — nothing to delete.",
            display_path(&p, &cwd)
        ),
        Err(e) => format!("Undo failed: {}", e),
    };
    refresh_undo_pending_count(app);
    app.push_system_msg(with_cli_caveat(app, &body));
}

/// `/undo-turn` — revert every edit that shares the most recent `turn_id`
/// in one operation. Lets a user back out a whole assistant submission
/// (one user message → potentially many tool calls) without typing
/// `/undo` repeatedly.
///
/// Falls back to a clear message when:
/// - the journal is empty,
/// - the most recent entry is unstamped (legacy / cron / sub-agent
///   side-channel), in which case the user should use `/undo` to step
///   back one entry at a time.
pub(super) fn cmd_undo_turn(app: &mut App) {
    let Some(cwd) = current_cwd(app) else {
        app.push_system_msg("Cannot determine current workspace cwd.".to_string());
        return;
    };
    let popped = edit_journal::pop_last_turn(&cwd);
    if popped.is_empty() {
        // Distinguish "journal empty" from "legacy tail" so the user knows
        // whether to retry with `/undo`.
        let body = if edit_journal::read_all(&cwd).is_empty() {
            "No edits left to undo.".to_string()
        } else {
            "Most recent edits have no turn id (legacy or scheduled). \
                 Use /undo to revert one entry at a time."
                .to_string()
        };
        app.push_system_msg(with_cli_caveat(app, &body));
        return;
    }

    let total = popped.len();
    let mut restored = 0usize;
    let mut deleted = 0usize;
    let mut already_absent = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for entry in &popped {
        match edit_journal::apply_undo(&cwd, entry) {
            Ok(UndoOutcome::Restored(_)) => restored += 1,
            Ok(UndoOutcome::Deleted(_)) => deleted += 1,
            Ok(UndoOutcome::AlreadyAbsent(_)) => already_absent += 1,
            Err(e) => failures.push(format!("{}: {}", entry.path, e)),
        }
    }

    let turn_id = popped
        .first()
        .and_then(|e| e.turn_id.as_deref())
        .map(|id| id.chars().take(8).collect::<String>())
        .unwrap_or_else(|| "(unknown)".to_string());

    let mut summary = format!(
        "Reverted turn {}: {} entrie{} processed (restored {}, deleted {}, already absent {}).",
        turn_id,
        total,
        if total == 1 { "" } else { "s" },
        restored,
        deleted,
        already_absent,
    );
    if !failures.is_empty() {
        summary.push_str(&format!("\nFailures ({}):", failures.len()));
        for failure in failures.iter().take(5) {
            summary.push_str(&format!("\n  - {}", failure));
        }
        if failures.len() > 5 {
            summary.push_str(&format!("\n  …and {} more.", failures.len() - 5));
        }
    }
    refresh_undo_pending_count(app);
    app.push_system_msg(with_cli_caveat(app, &summary));
}

/// `/checkpoints` — list edit-journal entries grouped by user turn.
///
/// Each user submission stamps a `turn_id` on every edit it makes (see
/// `Engine::submit_with_content`). This command reads the workspace
/// journal, groups by that id, and prints one line per turn with the
/// number of files touched, the total edit count, and a preview path.
/// Entries from older sessions whose `turn_id` is `None` are bundled into
/// a single "(legacy)" group.
pub(super) fn cmd_checkpoints(app: &mut App) {
    let Some(cwd) = current_cwd(app) else {
        app.push_system_msg("Cannot determine current workspace cwd.".to_string());
        return;
    };
    let entries = edit_journal::read_all(&cwd);
    if entries.is_empty() {
        app.push_system_msg(with_cli_caveat(app, "No edits recorded yet."));
        return;
    }
    let groups = group_by_turn(&entries);
    let mut lines = vec![format!(
        "Checkpoints ({} turn{}, {} edits total):",
        groups.len(),
        if groups.len() == 1 { "" } else { "s" },
        entries.len()
    )];
    for group in &groups {
        let label = group
            .turn_id
            .as_deref()
            .map(|id| id.chars().take(8).collect::<String>())
            .unwrap_or_else(|| "(legacy)".to_string());
        let unique_files = group.unique_file_count();
        let total_edits = group.edit_count();
        let preview = group.first_path().unwrap_or("(no path)");
        let extra = if unique_files > 1 {
            format!(" (+{} more)", unique_files - 1)
        } else {
            String::new()
        };
        lines.push(format!(
            "  {} ({}): {} edit{} on {} file{} · {}{}",
            label,
            short_ts(group.last_ts),
            total_edits,
            if total_edits == 1 { "" } else { "s" },
            unique_files,
            if unique_files == 1 { "" } else { "s" },
            preview,
            extra
        ));
    }
    lines.push(
        "Use /undo-turn to revert the latest turn, /undo to step back one entry.".to_string(),
    );
    app.push_system_msg(with_cli_caveat(app, &lines.join("\n")));
}

/// Per-turn checkpoint group. `paths_in_order` keeps every entry's path
/// (with repetition) so callers can recover both the unique file count
/// and the total edit count without scanning the journal again.
struct CheckpointGroup {
    turn_id: Option<String>,
    last_ts: u64,
    paths_in_order: Vec<String>,
}

impl CheckpointGroup {
    fn edit_count(&self) -> usize {
        self.paths_in_order.len()
    }

    fn unique_file_count(&self) -> usize {
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for path in &self.paths_in_order {
            seen.insert(path.as_str());
        }
        seen.len()
    }

    fn first_path(&self) -> Option<&str> {
        self.paths_in_order.first().map(String::as_str)
    }
}

fn group_by_turn(entries: &[EditEntry]) -> Vec<CheckpointGroup> {
    let mut groups: Vec<CheckpointGroup> = Vec::new();
    for entry in entries {
        let key = entry.turn_id.clone();
        match groups.last_mut() {
            Some(last) if last.turn_id == key => {
                last.last_ts = last.last_ts.max(entry.ts);
                last.paths_in_order.push(entry.path.clone());
            }
            _ => groups.push(CheckpointGroup {
                turn_id: key,
                last_ts: entry.ts,
                paths_in_order: vec![entry.path.clone()],
            }),
        }
    }
    groups
}

fn current_cwd(app: &App) -> Option<PathBuf> {
    app.engine.tool_ctx.try_read().ok().map(|c| c.cwd.clone())
}

/// Recompute the cached undo-pending count from disk. Called after any
/// event that changes the workspace edit journal: a successful Edit/Write/
/// AstEdit tool call, `/undo`, `/undo-turn`, session resume, or startup.
/// Falls back to 0 when the cwd cannot be resolved (the previous count
/// would have been stale anyway).
pub(crate) fn refresh_undo_pending_count(app: &mut App) {
    app.undo_pending_count = current_cwd(app)
        .map(|cwd| edit_journal::read_all(&cwd).len() as u32)
        .unwrap_or(0);
}

fn display_path(path: &std::path::Path, cwd: &std::path::Path) -> String {
    path.strip_prefix(cwd)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string_lossy().to_string())
}

fn short_ts(ts: u64) -> String {
    // Avoid pulling chrono just for a small UX touch — emit raw seconds.
    format!("ts {}", ts)
}

/// Append a CLI-provider caveat to journal-related output. The journal
/// only sees code-cli native tool calls; CLI providers (Claude Code,
/// Codex, Gemini CLI) edit files through their own tool pipelines and
/// those edits never reach this journal. Without this warning a user can
/// wrongly conclude that "no edits" or a partial /undo means the
/// workspace is clean.
fn with_cli_caveat(app: &App, body: &str) -> String {
    if app.provider_mode == "cli" {
        format!(
            "{body}\nNote: this workspace is using a CLI provider — edits made by the \
external CLI bypass this journal and cannot be reverted with /undo."
        )
    } else {
        body.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, ts: u64, turn_id: Option<&str>) -> EditEntry {
        let mut e = EditEntry::new("edit", path, Some("v0".into()), "v1");
        e.ts = ts;
        e.turn_id = turn_id.map(str::to_string);
        e
    }

    #[test]
    fn group_by_turn_counts_repeated_edits_separately() {
        // Same file edited three times in one turn; another file once.
        let entries = vec![
            entry("a.rs", 1, Some("turn-A")),
            entry("a.rs", 2, Some("turn-A")),
            entry("a.rs", 3, Some("turn-A")),
            entry("b.rs", 4, Some("turn-A")),
        ];

        let groups = group_by_turn(&entries);

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].edit_count(), 4);
        assert_eq!(groups[0].unique_file_count(), 2);
        assert_eq!(groups[0].first_path(), Some("a.rs"));
        assert_eq!(groups[0].last_ts, 4);
    }

    #[test]
    fn group_by_turn_separates_distinct_turn_ids() {
        let entries = vec![
            entry("a.rs", 1, Some("turn-A")),
            entry("b.rs", 2, Some("turn-B")),
            entry("c.rs", 3, None),
        ];

        let groups = group_by_turn(&entries);

        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].turn_id.as_deref(), Some("turn-A"));
        assert_eq!(groups[1].turn_id.as_deref(), Some("turn-B"));
        assert_eq!(groups[2].turn_id, None);
    }
}
