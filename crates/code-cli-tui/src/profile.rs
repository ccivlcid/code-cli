//! Frame-time profiler gated by `CODE_CLI_PROFILE_FRAMES`.
//!
//! Disabled by default. When the env var is set to a non-empty / non-zero
//! value, per-iteration spans of the TUI event loop are accumulated in
//! memory and flushed every 5 seconds (and on `Drop`) to
//! `.code-cli/profile.log` in the current working directory.
//!
//! Cost when disabled: one branch (`Option::None` short-circuit) per
//! `start()` / `record()` call. No heap activity, no syscalls.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::time::{Duration, Instant};

pub(crate) struct FrameProfiler {
    enabled: bool,
    out: Option<File>,
    spans: BTreeMap<&'static str, SpanStats>,
    frames_total: u64,
    frames_dirty: u64,
    last_flush: Instant,
    flush_interval: Duration,
}

#[derive(Default)]
struct SpanStats {
    total: Duration,
    count: u64,
    max: Duration,
}

impl FrameProfiler {
    pub(crate) fn from_env() -> Self {
        let enabled = std::env::var("CODE_CLI_PROFILE_FRAMES")
            .ok()
            .filter(|v| !v.is_empty() && v != "0")
            .is_some();
        let out = if enabled {
            let dir = std::path::Path::new(".code-cli");
            if !dir.exists() {
                let _ = std::fs::create_dir_all(dir);
            }
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("profile.log"))
                .ok()
        } else {
            None
        };
        let mut profiler = Self {
            enabled: enabled && out.is_some(),
            out,
            spans: BTreeMap::new(),
            frames_total: 0,
            frames_dirty: 0,
            last_flush: Instant::now(),
            flush_interval: Duration::from_secs(5),
        };
        if profiler.enabled
            && let Some(file) = profiler.out.as_mut()
        {
            let _ = writeln!(
                file,
                "[code-cli profile] session start unix={}",
                current_unix_secs(),
            );
        }
        profiler
    }

    /// Returns `Some(now)` when profiling is on; `None` short-circuits all
    /// downstream timing work in the call site at zero cost.
    pub(crate) fn start(&self) -> Option<Instant> {
        if self.enabled {
            Some(Instant::now())
        } else {
            None
        }
    }

    pub(crate) fn record(&mut self, name: &'static str, started: Option<Instant>) {
        let Some(t) = started else { return };
        let elapsed = t.elapsed();
        let stats = self.spans.entry(name).or_default();
        stats.total += elapsed;
        stats.count += 1;
        if elapsed > stats.max {
            stats.max = elapsed;
        }
    }

    pub(crate) fn end_frame(&mut self, was_dirty: bool) {
        if !self.enabled {
            return;
        }
        self.frames_total += 1;
        if was_dirty {
            self.frames_dirty += 1;
        }
        if self.last_flush.elapsed() >= self.flush_interval {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let Some(file) = self.out.as_mut() else {
            return;
        };
        if self.frames_total == 0 && self.spans.is_empty() {
            return;
        }
        let dirty_pct = if self.frames_total > 0 {
            100.0 * self.frames_dirty as f64 / self.frames_total as f64
        } else {
            0.0
        };
        let _ = writeln!(
            file,
            "[code-cli profile] window: frames={} dirty={} ({:.0}%)",
            self.frames_total, self.frames_dirty, dirty_pct,
        );
        for (name, stats) in &self.spans {
            let avg_us = if stats.count > 0 {
                stats.total.as_micros() / stats.count as u128
            } else {
                0
            };
            let _ = writeln!(
                file,
                "[code-cli profile]   {:28} count={:>6} avg={:>6}us max={:>6}us total={:>7}ms",
                name,
                stats.count,
                avg_us,
                stats.max.as_micros(),
                stats.total.as_millis(),
            );
        }
        let _ = file.flush();
        self.spans.clear();
        self.frames_total = 0;
        self.frames_dirty = 0;
        self.last_flush = Instant::now();
    }
}

impl Drop for FrameProfiler {
    fn drop(&mut self) {
        if self.enabled {
            self.flush();
        }
    }
}

fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
