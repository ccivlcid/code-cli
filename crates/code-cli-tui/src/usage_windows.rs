//! Rolling token-usage accounting observed by the TUI.
//!
//! Provider quota APIs are inconsistent: direct API providers can expose
//! rate-limit headers, Anthropic OAuth has a usage endpoint, but delegated CLI
//! providers such as Codex/Gemini often only report per-turn tokens. This module
//! persists those observed turn totals so the status bar can show recent local
//! usage windows even when the upstream CLI does not publish account quota.

use code_cli_provider::TokenUsage;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const FIVE_HOURS_SECS: u64 = 5 * 60 * 60;
const WEEK_SECS: u64 = 7 * 24 * 60 * 60;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct UsageWindowTotals {
    pub(crate) five_hour_tokens: u64,
    pub(crate) week_tokens: u64,
}

impl UsageWindowTotals {
    pub(crate) fn has_usage(self) -> bool {
        self.five_hour_tokens > 0 || self.week_tokens > 0
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct UsageLedgerEntry {
    ts: u64,
    provider: String,
    mode: String,
    model: String,
    input_tokens: u64,
    output_tokens: u64,
}

impl UsageLedgerEntry {
    fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    fn matches_runtime(&self, provider: &str, mode: &str, model: &str) -> bool {
        self.provider == provider && self.mode == mode && self.model == model
    }
}

pub(crate) fn load_usage_windows(provider: &str, mode: &str, model: &str) -> UsageWindowTotals {
    let Some(path) = ledger_path() else {
        return UsageWindowTotals::default();
    };
    let Ok(entries) = read_entries(&path) else {
        return UsageWindowTotals::default();
    };
    summarize_entries(&entries, provider, mode, model, now_secs())
}

pub(crate) fn record_turn_usage(
    provider: &str,
    mode: &str,
    model: &str,
    usage: &TokenUsage,
) -> UsageWindowTotals {
    let total_tokens = u64::from(usage.input_tokens).saturating_add(u64::from(usage.output_tokens));
    if total_tokens == 0 {
        return load_usage_windows(provider, mode, model);
    }

    let Some(path) = ledger_path() else {
        return UsageWindowTotals::default();
    };
    let ts = now_secs();
    let entry = UsageLedgerEntry {
        ts,
        provider: provider.to_string(),
        mode: mode.to_string(),
        model: model.to_string(),
        input_tokens: u64::from(usage.input_tokens),
        output_tokens: u64::from(usage.output_tokens),
    };

    let _ = append_entry(&path, &entry);
    let _ = prune_old_entries(&path, ts);
    let entries = read_entries(&path).unwrap_or_default();
    summarize_entries(&entries, provider, mode, model, ts)
}

fn ledger_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".code-cli").join("token-usage.jsonl"))
}

fn append_entry(path: &Path, entry: &UsageLedgerEntry) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    serde_json::to_writer(&mut file, entry)?;
    file.write_all(b"\n")?;
    Ok(())
}

fn prune_old_entries(path: &Path, now: u64) -> std::io::Result<()> {
    let entries = read_entries(path)?;
    let keep_after = now.saturating_sub(WEEK_SECS);
    let retained: Vec<UsageLedgerEntry> = entries
        .into_iter()
        .filter(|entry| entry.ts >= keep_after)
        .collect();
    write_entries(path, &retained)
}

fn read_entries(path: &Path) -> std::io::Result<Vec<UsageLedgerEntry>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let reader = std::io::BufReader::new(file);
    let mut entries = Vec::new();
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<UsageLedgerEntry>(&line) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

fn write_entries(path: &Path, entries: &[UsageLedgerEntry]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    for entry in entries {
        serde_json::to_writer(&mut file, entry)?;
        file.write_all(b"\n")?;
    }
    Ok(())
}

fn summarize_entries(
    entries: &[UsageLedgerEntry],
    provider: &str,
    mode: &str,
    model: &str,
    now: u64,
) -> UsageWindowTotals {
    let five_hour_start = now.saturating_sub(FIVE_HOURS_SECS);
    let week_start = now.saturating_sub(WEEK_SECS);
    let mut totals = UsageWindowTotals::default();
    for entry in entries
        .iter()
        .filter(|entry| entry.matches_runtime(provider, mode, model))
    {
        if entry.ts >= week_start {
            totals.week_tokens = totals.week_tokens.saturating_add(entry.total_tokens());
        }
        if entry.ts >= five_hour_start {
            totals.five_hour_tokens = totals.five_hour_tokens.saturating_add(entry.total_tokens());
        }
    }
    totals
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(ts: u64, provider: &str, mode: &str, model: &str, tokens: u64) -> UsageLedgerEntry {
        UsageLedgerEntry {
            ts,
            provider: provider.to_string(),
            mode: mode.to_string(),
            model: model.to_string(),
            input_tokens: tokens,
            output_tokens: 0,
        }
    }

    #[test]
    fn summarizes_five_hour_and_week_windows_for_active_provider() {
        let now = 10_000_000;
        let entries = vec![
            entry(now - 60, "openai", "cli", "gpt-5.5", 100),
            entry(now - FIVE_HOURS_SECS - 60, "openai", "cli", "gpt-5.5", 200),
            entry(now - WEEK_SECS - 60, "openai", "cli", "gpt-5.5", 400),
            entry(now - 60, "gemini", "cli", "gemini-3.1-pro-preview", 800),
            entry(now - 60, "openai", "cli", "gpt-5.4", 1600),
        ];

        let totals = summarize_entries(&entries, "openai", "cli", "gpt-5.5", now);

        assert_eq!(totals.five_hour_tokens, 100);
        assert_eq!(totals.week_tokens, 300);
    }
}
