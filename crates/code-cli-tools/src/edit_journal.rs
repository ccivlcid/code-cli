//! Per-edit journal that powers `/undo`.
//!
//! Every successful `Write` or `Edit` appends an entry to
//! `.code-cli/edits/journal.jsonl`. Each line is one JSON object describing
//! the file's pre-edit state, so the most recent edit can be reverted
//! without involving git. This is intentionally simpler than git stash:
//! it works in non-git workspaces and is invisible to the user's normal
//! VCS history.
//!
//! On disk:
//! ```text
//! .code-cli/edits/journal.jsonl
//!   {"ts":1700000000,"op":"write","path":"src/lib.rs","before_content":"old","after_content":"new"}
//!   {"ts":1700000001,"op":"edit","path":"src/main.rs","before_content":"...","after_content":"..."}
//! ```
//!
//! `pop_last` removes and returns the trailing entry; `apply_undo` writes
//! `before_content` back to disk (or deletes the file if `before_content`
//! is null, meaning the recorded op was a creation).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Process-wide journal lock. Protects `read_to_string` → mutate → `write`
/// races between concurrent `pop_last`/`pop_last_turn` callers and
/// concurrent `append` writes from cron / sub-agents / interactive `/undo`.
/// Granularity is intentionally coarse (one mutex for every cwd) — the
/// journal is touched only on edits and slash commands, contention is
/// negligible.
fn journal_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn acquire_journal_lock() -> MutexGuard<'static, ()> {
    match journal_lock().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// A recorded pre-edit state, sufficient to revert one tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditEntry {
    /// Seconds since UNIX epoch when the edit was applied.
    pub ts: u64,
    /// "write" or "edit".
    pub op: String,
    /// Path written/edited, relative to cwd when possible (else absolute).
    pub path: String,
    /// File contents BEFORE the operation. `None` means the file did not
    /// exist (a new file was created); undo will delete it.
    pub before_content: Option<String>,
    /// File contents AFTER the operation. Used for sanity-check during undo.
    pub after_content: String,
    /// Turn id stamped by `Engine::submit_with_content`. Entries written
    /// with the same `turn_id` belong to one user submission and can be
    /// undone as a unit by `/checkpoints`. `serde(default)` keeps older
    /// journal lines (which lack this field) loadable as `None`.
    #[serde(default)]
    pub turn_id: Option<String>,
}

impl EditEntry {
    pub fn new(
        op: impl Into<String>,
        path: impl Into<String>,
        before_content: Option<String>,
        after_content: impl Into<String>,
    ) -> Self {
        Self {
            ts: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            op: op.into(),
            path: path.into(),
            before_content,
            after_content: after_content.into(),
            turn_id: None,
        }
    }

    /// Builder: attach the user-turn id under which this edit ran. Use
    /// `EditEntry::new(...).with_turn_id(ctx.turn_id.clone())` so a turn
    /// without a stamped id (cron, sub-agent) silently records `None`.
    pub fn with_turn_id(mut self, turn_id: Option<String>) -> Self {
        self.turn_id = turn_id;
        self
    }
}

/// `<cwd>/.code-cli/edits/journal.jsonl`
pub fn journal_path(cwd: &Path) -> PathBuf {
    cwd.join(".code-cli").join("edits").join("journal.jsonl")
}

/// Append `entry` to the journal. Best-effort: a failure to record never
/// fails the underlying edit.
pub fn append(cwd: &Path, entry: &EditEntry) {
    let _guard = acquire_journal_lock();
    let path = journal_path(cwd);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(line) = serde_json::to_string(entry) else {
        return;
    };
    use std::fs::OpenOptions;
    use std::io::Write;
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = writeln!(f, "{}", line);
}

/// Read all journal entries in chronological order. Malformed lines are
/// skipped silently — the journal is best-effort and a single bad row should
/// not hide the rest of the history. Returns an empty vec if missing.
pub fn read_all(cwd: &Path) -> Vec<EditEntry> {
    let _guard = acquire_journal_lock();
    let path = journal_path(cwd);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<EditEntry>(line).ok())
        .collect()
}

/// Remove and return the most recent journal entry, or `None` if the
/// journal is empty / missing.
pub fn pop_last(cwd: &Path) -> Option<EditEntry> {
    let _guard = acquire_journal_lock();
    let path = journal_path(cwd);
    let raw = std::fs::read_to_string(&path).ok()?;
    let mut lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let last_line = lines.pop()?.to_string();
    let entry: EditEntry = serde_json::from_str(&last_line).ok()?;
    let rewritten = lines.join("\n");
    let mut to_write = rewritten;
    if !to_write.is_empty() {
        to_write.push('\n');
    }
    let _ = std::fs::write(&path, to_write);
    Some(entry)
}

/// Remove and return every journal entry that shares the most recent
/// `turn_id`, in reverse chronological order (newest first), so the caller
/// can `apply_undo` each one safely.
///
/// Returns an empty vec when:
/// - the journal is empty or missing, or
/// - the most recent entry has `turn_id == None` (legacy entries are not
///   safely groupable as a unit; use `pop_last` for one-step revert).
///
/// The function operates on the *contiguous trailing run* of entries that
/// share the same `turn_id`. Because `Engine::submit_with_content` holds
/// `turn_lock` for the entirety of a turn, a turn's entries are always
/// contiguous in the journal — but cron / sub-agents may interleave with
/// `turn_id == None`, which break the run and stop the scan.
pub fn pop_last_turn(cwd: &Path) -> Vec<EditEntry> {
    let _guard = acquire_journal_lock();
    let path = journal_path(cwd);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let entries: Vec<EditEntry> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<EditEntry>(l).ok())
        .collect();
    let Some(last) = entries.last() else {
        return Vec::new();
    };
    let Some(target_id) = last.turn_id.clone() else {
        // Most recent entry is legacy / unstamped — bail. Caller should fall
        // back to single-step `pop_last` undo.
        return Vec::new();
    };
    // Scan from the tail and find where the run of matching turn_ids ends.
    let mut split_idx = entries.len();
    for (idx, entry) in entries.iter().enumerate().rev() {
        if entry.turn_id.as_ref() == Some(&target_id) {
            split_idx = idx;
        } else {
            break;
        }
    }
    let kept = &entries[..split_idx];
    let popped: Vec<EditEntry> = entries[split_idx..].iter().cloned().rev().collect();

    // Rewrite the journal without the popped entries.
    let mut to_write = String::new();
    for entry in kept {
        if let Ok(line) = serde_json::to_string(entry) {
            to_write.push_str(&line);
            to_write.push('\n');
        }
    }
    let _ = std::fs::write(&path, to_write);
    popped
}

/// Apply the inverse of `entry` against the workspace at `cwd`. The path
/// inside the entry is resolved relative to `cwd` if it is not already
/// absolute.
pub fn apply_undo(cwd: &Path, entry: &EditEntry) -> Result<UndoOutcome, std::io::Error> {
    let target = if Path::new(&entry.path).is_absolute() {
        PathBuf::from(&entry.path)
    } else {
        cwd.join(&entry.path)
    };
    match &entry.before_content {
        None => {
            // Originally a creation → undo deletes.
            if target.exists() {
                std::fs::remove_file(&target)?;
                Ok(UndoOutcome::Deleted(target))
            } else {
                Ok(UndoOutcome::AlreadyAbsent(target))
            }
        }
        Some(before) => {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&target, before)?;
            Ok(UndoOutcome::Restored(target))
        }
    }
}

/// What `apply_undo` did. Surfaced so the UI can phrase the message.
#[derive(Debug)]
pub enum UndoOutcome {
    /// Wrote the previous file contents back.
    Restored(PathBuf),
    /// The recorded op was a creation; the file was deleted.
    Deleted(PathBuf),
    /// Recorded op was a creation but the file was already gone.
    AlreadyAbsent(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn append_and_pop_last() {
        let dir = TempDir::new().unwrap();
        let entry1 = EditEntry::new("write", "a.txt", Some("v1".to_string()), "v2");
        let entry2 = EditEntry::new("edit", "b.txt", Some("x".to_string()), "y");
        append(dir.path(), &entry1);
        append(dir.path(), &entry2);

        let popped = pop_last(dir.path()).expect("entry2");
        assert_eq!(popped.path, "b.txt");
        assert_eq!(popped.before_content.as_deref(), Some("x"));
        let popped = pop_last(dir.path()).expect("entry1");
        assert_eq!(popped.path, "a.txt");
        assert!(pop_last(dir.path()).is_none());
    }

    #[test]
    fn undo_restores_modified_file() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("hello.txt");
        std::fs::write(&target, "after").unwrap();
        let entry = EditEntry::new("edit", "hello.txt", Some("before".into()), "after");
        let outcome = apply_undo(dir.path(), &entry).unwrap();
        assert!(matches!(outcome, UndoOutcome::Restored(_)));
        let restored = std::fs::read_to_string(&target).unwrap();
        assert_eq!(restored, "before");
    }

    #[test]
    fn read_all_returns_entries_in_chronological_order_without_modifying_journal() {
        let dir = TempDir::new().unwrap();
        let e1 = EditEntry::new("write", "a.txt", None, "v1");
        let e2 = EditEntry::new("edit", "b.txt", Some("x".into()), "y");
        append(dir.path(), &e1);
        append(dir.path(), &e2);

        let entries = read_all(dir.path());
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, "a.txt");
        assert_eq!(entries[1].path, "b.txt");

        // read_all must not mutate the file: pop_last should still return the latest.
        let popped = pop_last(dir.path()).expect("entry still present after read_all");
        assert_eq!(popped.path, "b.txt");
    }

    #[test]
    fn read_all_skips_malformed_lines() {
        let dir = TempDir::new().unwrap();
        let e1 = EditEntry::new("write", "ok.txt", None, "v1");
        append(dir.path(), &e1);
        // Inject a junk line between two valid entries.
        let path = journal_path(dir.path());
        let raw = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{}{{not json}}\n", raw)).unwrap();
        let e2 = EditEntry::new("edit", "ok2.txt", Some("a".into()), "b");
        append(dir.path(), &e2);

        let entries = read_all(dir.path());
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, "ok.txt");
        assert_eq!(entries[1].path, "ok2.txt");
    }

    #[test]
    fn undo_deletes_created_file() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("new.txt");
        std::fs::write(&target, "created").unwrap();
        let entry = EditEntry::new("write", "new.txt", None, "created");
        let outcome = apply_undo(dir.path(), &entry).unwrap();
        assert!(matches!(outcome, UndoOutcome::Deleted(_)));
        assert!(!target.exists());
    }

    #[test]
    fn pop_last_turn_returns_only_trailing_run() {
        let dir = TempDir::new().unwrap();
        // turn-A: 2 entries, turn-B: 3 entries (most recent)
        for path in ["a.rs", "b.rs"] {
            append(
                dir.path(),
                &EditEntry::new("edit", path, Some("v0".into()), "v1")
                    .with_turn_id(Some("turn-A".to_string())),
            );
        }
        for path in ["c.rs", "d.rs", "e.rs"] {
            append(
                dir.path(),
                &EditEntry::new("edit", path, Some("v0".into()), "v1")
                    .with_turn_id(Some("turn-B".to_string())),
            );
        }

        let popped = pop_last_turn(dir.path());

        // Newest-first, only turn-B's three entries.
        assert_eq!(popped.len(), 3);
        let paths: Vec<&str> = popped.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, vec!["e.rs", "d.rs", "c.rs"]);

        // turn-A entries survive untouched in chronological order.
        let remaining = read_all(dir.path());
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].path, "a.rs");
        assert_eq!(remaining[1].path, "b.rs");
    }

    #[test]
    fn pop_last_turn_returns_empty_when_legacy_tail() {
        let dir = TempDir::new().unwrap();
        // No turn_id stamped — treated as legacy, must not be popped as a unit.
        append(
            dir.path(),
            &EditEntry::new("edit", "x.rs", Some("v0".into()), "v1"),
        );
        append(
            dir.path(),
            &EditEntry::new("edit", "y.rs", Some("v0".into()), "v1"),
        );

        let popped = pop_last_turn(dir.path());

        assert!(popped.is_empty());
        // Journal must remain untouched.
        assert_eq!(read_all(dir.path()).len(), 2);
    }

    #[test]
    fn pop_last_turn_stops_at_foreign_turn_id() {
        let dir = TempDir::new().unwrap();
        // turn-A → cron (None) → turn-A again. The trailing run is just the
        // last "turn-A" entry — cron entry breaks the run.
        append(
            dir.path(),
            &EditEntry::new("edit", "a.rs", Some("v0".into()), "v1")
                .with_turn_id(Some("turn-A".to_string())),
        );
        append(
            dir.path(),
            &EditEntry::new("edit", "b.rs", Some("v0".into()), "v1"),
        );
        append(
            dir.path(),
            &EditEntry::new("edit", "c.rs", Some("v0".into()), "v1")
                .with_turn_id(Some("turn-A".to_string())),
        );

        let popped = pop_last_turn(dir.path());

        // Only the final "turn-A" entry — cron entry must remain in journal.
        assert_eq!(popped.len(), 1);
        assert_eq!(popped[0].path, "c.rs");
        let remaining = read_all(dir.path());
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].path, "a.rs");
        assert_eq!(remaining[1].path, "b.rs");
    }

    #[test]
    fn pop_last_turn_returns_empty_for_missing_journal() {
        let dir = TempDir::new().unwrap();
        let popped = pop_last_turn(dir.path());
        assert!(popped.is_empty());
    }
}
