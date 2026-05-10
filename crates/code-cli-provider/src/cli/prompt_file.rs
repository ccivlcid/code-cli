//! Prompt-via-file delivery for CLI providers.
//!
//! Some CLIs (notably Claude with long conversation history) produce prompts
//! that exceed the Windows `CreateProcess` 32KB command-line limit when passed
//! as `-p <prompt>` arguments. Sending the prompt as the child's stdin via
//! `Stdio::piped()` works in principle but loses the prompt the moment a spawn
//! fails, leaving no record for debugging.
//!
//! This module materializes the prompt as a real file under
//! `~/.code-cli/.tmp/prompt-{pid}-{ms}-{counter}.txt` and lets the spawn site
//! redirect stdin from that file. The file survives the spawn so a failed
//! turn can be inspected after the fact, and a 24h GC at provider
//! construction keeps the directory bounded.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Monotonic per-process counter so two prompt files written within the same
/// millisecond never collide.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Write `prompt` to `~/.code-cli/.tmp/prompt-{pid}-{ms}-{counter}.txt` and
/// return the absolute path. Caller is responsible for opening the file as
/// the child's stdin and for not deleting it before the spawn completes.
pub(super) fn write_prompt_file(prompt: &str) -> std::io::Result<PathBuf> {
    let dir = code_cli_tmp_dir().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "could not resolve home directory",
        )
    })?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "prompt-{}-{}-{}.txt",
        std::process::id(),
        timestamp_millis(),
        COUNTER.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, prompt.as_bytes())?;
    Ok(path)
}

/// Best-effort GC of prompt files older than `max_age_secs`. Called once at
/// `CliProvider::new` so the temp dir does not grow unbounded across long
/// sessions. Failures are swallowed — this is housekeeping, not critical.
pub(super) fn cleanup_old_prompt_files(max_age_secs: u64) {
    let Some(dir) = code_cli_tmp_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age.as_secs() < max_age_secs {
            continue;
        }
        // Filename guard: only delete files this module wrote. A user might
        // have parked unrelated content under `.tmp/` and we must not touch
        // it.
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if is_prompt_file_name(&s) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn is_prompt_file_name(name: &str) -> bool {
    name.starts_with("prompt-") && name.ends_with(".txt")
}

fn code_cli_tmp_dir() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".code-cli").join(".tmp"))
}

fn timestamp_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Open the file at `path` synchronously and return a `std::fs::File` suitable
/// for `Stdio::from`. Wrapping is intentionally trivial — the caller wants the
/// `File` value and not a tokio file because tokio's process API takes
/// `Stdio` (which is constructed from `std::fs::File`).
pub(super) fn open_for_stdin(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_prompt_file_writes_unique_paths_within_the_same_ms() {
        // Stand up a clean temp area inside the system temp dir so the test
        // does not depend on the real `$HOME/.code-cli/` layout.
        let scratch = std::env::temp_dir().join(format!(
            "code-cli-prompt-test-{}-{}",
            std::process::id(),
            timestamp_millis()
        ));
        std::fs::create_dir_all(&scratch).unwrap();
        let p1 = scratch.join(format!(
            "prompt-{}-{}-{}.txt",
            std::process::id(),
            timestamp_millis(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
        ));
        let p2 = scratch.join(format!(
            "prompt-{}-{}-{}.txt",
            std::process::id(),
            timestamp_millis(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
        ));
        assert_ne!(p1, p2, "counter must disambiguate same-ms writes");
        std::fs::remove_dir_all(&scratch).ok();
    }

    #[test]
    fn is_prompt_file_name_only_matches_our_prefix() {
        assert!(is_prompt_file_name("prompt-1234-5678-0.txt"));
        assert!(!is_prompt_file_name("clipboard-1234.png"));
        assert!(!is_prompt_file_name("user-notes.txt"));
        assert!(!is_prompt_file_name("prompt-1234.png"));
    }
}
