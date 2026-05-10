//! Self-verification loop. Runs a user-configured shell command after a
//! turn that touched files, and depending on `[verify].on_failure` either:
//!
//! - injects the failure output as a follow-up user message so the model
//!   can fix the regression (`feedback` mode, default), or
//! - surfaces the failure to the user without re-prompting (`ask`, `off`).
//!
//! The command runs through the shell so that pipes (`cargo check 2>&1 |
//! tail -10`) and chains keep working. Output is always truncated to the
//! last `MAX_OUTPUT_LINES` lines to keep the model's follow-up prompt
//! within budget.

use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;

/// Hard cap on combined stdout+stderr captured per command. Anything over
/// this is truncated to the last N lines so the follow-up prompt stays
/// small. Picked to keep the model's context window healthy.
const MAX_OUTPUT_LINES: usize = 80;

/// Hard wall-clock cap on a single verify run. Stops a stuck `cargo
/// check` from hanging the loop indefinitely.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(180);

/// Result of one verify run.
#[derive(Debug, Clone, serde::Serialize)]
pub struct VerifyOutcome {
    /// Exit status. `None` when the command did not produce a status (e.g.
    /// timeout, spawn failure).
    pub exit_code: Option<i32>,
    /// Combined stdout+stderr, truncated to the last [`MAX_OUTPUT_LINES`]
    /// lines.
    pub output: String,
    /// True when the command exited with a zero status code.
    pub success: bool,
    /// True when the run was aborted by the cancellation token before
    /// completion.
    pub cancelled: bool,
    /// True when the run was killed by [`VERIFY_TIMEOUT`].
    pub timed_out: bool,
}

impl VerifyOutcome {
    /// User-facing summary line. Includes only the failure tail to keep
    /// the system message small.
    pub fn summary(&self) -> String {
        if self.cancelled {
            return "verify cancelled".to_string();
        }
        if self.timed_out {
            return "verify timed out".to_string();
        }
        match (self.success, self.exit_code) {
            (true, _) => "verify passed".to_string(),
            (false, Some(code)) => format!("verify failed (exit {code})"),
            (false, None) => "verify failed".to_string(),
        }
    }
}

/// Run `command` through the platform shell with stdout+stderr captured.
/// Honors a cancellation flag (polled while the child is running) and a
/// hard timeout.
pub async fn run_verify_command(command: &str, cancel: Arc<AtomicBool>) -> VerifyOutcome {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return VerifyOutcome {
            exit_code: Some(0),
            output: String::new(),
            success: true,
            cancelled: false,
            timed_out: false,
        };
    }

    if cancel.load(Ordering::Relaxed) {
        return VerifyOutcome {
            exit_code: None,
            output: String::new(),
            success: false,
            cancelled: true,
            timed_out: false,
        };
    }

    let mut cmd = build_shell_command(trimmed);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return VerifyOutcome {
                exit_code: None,
                output: format!("failed to spawn verify command: {err}"),
                success: false,
                cancelled: false,
                timed_out: false,
            };
        }
    };

    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();

    let combined = async {
        let mut out_buf = String::new();
        let mut err_buf = String::new();
        if let Some(mut s) = stdout.take() {
            let _ = s.read_to_string(&mut out_buf).await;
        }
        if let Some(mut s) = stderr.take() {
            let _ = s.read_to_string(&mut err_buf).await;
        }
        (out_buf, err_buf)
    };

    let wait = async {
        let mut interval = tokio::time::interval(Duration::from_millis(200));
        loop {
            interval.tick().await;
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                return Err(VerifyAbort::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) => continue,
                Err(err) => {
                    return Err(VerifyAbort::Io(err.to_string()));
                }
            }
        }
    };

    let result = timeout(VERIFY_TIMEOUT, wait).await;
    let (out_buf, err_buf) = combined.await;
    let combined = combine_streams(&out_buf, &err_buf);

    match result {
        Ok(Ok(status)) => VerifyOutcome {
            exit_code: status.code(),
            output: combined,
            success: status.success(),
            cancelled: false,
            timed_out: false,
        },
        Ok(Err(VerifyAbort::Cancelled)) => VerifyOutcome {
            exit_code: None,
            output: combined,
            success: false,
            cancelled: true,
            timed_out: false,
        },
        Ok(Err(VerifyAbort::Io(message))) => VerifyOutcome {
            exit_code: None,
            output: format!("{combined}\n[wait error: {message}]"),
            success: false,
            cancelled: false,
            timed_out: false,
        },
        Err(_) => VerifyOutcome {
            exit_code: None,
            output: combined,
            success: false,
            cancelled: false,
            timed_out: true,
        },
    }
}

enum VerifyAbort {
    Cancelled,
    Io(String),
}

#[cfg(unix)]
fn build_shell_command(command: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command);
    cmd
}

#[cfg(windows)]
fn build_shell_command(command: &str) -> Command {
    // Use cmd.exe (universal on Windows) — PowerShell startup latency
    // would dwarf a fast `cargo check`.
    let mut cmd = Command::new("cmd");
    cmd.arg("/C").arg(command);
    cmd
}

/// Merge stdout + stderr into one buffer and trim to the last
/// [`MAX_OUTPUT_LINES`] lines so the follow-up prompt stays small.
fn combine_streams(stdout: &str, stderr: &str) -> String {
    let mut combined = String::new();
    if !stdout.is_empty() {
        combined.push_str(stdout);
    }
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(stderr);
    }
    truncate_to_last_lines(&combined, MAX_OUTPUT_LINES)
}

fn truncate_to_last_lines(text: &str, max_lines: usize) -> String {
    if max_lines == 0 {
        return String::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max_lines {
        return text.trim_end_matches('\n').to_string();
    }
    let elided = lines.len() - max_lines;
    let tail = &lines[lines.len() - max_lines..];
    let mut out = format!("[…{elided} earlier line(s) elided…]\n");
    out.push_str(&tail.join("\n"));
    out
}

/// Format a verify failure into the user-message text injected back into
/// the next turn under `feedback` mode. Concise enough that the model can
/// re-attempt without bloating context.
pub fn format_failure_feedback(command: &str, outcome: &VerifyOutcome) -> String {
    format!(
        "Self-verification failed after your last edits.\n\
         Command: {cmd}\n\
         Status: {status}\n\
         --- output (last {lines} lines) ---\n\
         {body}\n\
         --- end ---\n\
         Please diagnose the failure and patch the code so the command \
         passes. Do not retry the same edit verbatim if it caused the \
         regression.",
        cmd = command,
        status = outcome.summary(),
        lines = MAX_OUTPUT_LINES,
        body = if outcome.output.trim().is_empty() {
            "(no output)".to_string()
        } else {
            outcome.output.clone()
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_short_output_intact() {
        let input = "line1\nline2\nline3";
        assert_eq!(truncate_to_last_lines(input, 80), input);
    }

    #[test]
    fn truncate_keeps_only_last_n_lines() {
        let input: String = (1..=120).map(|i| format!("line{i}\n")).collect();
        let out = truncate_to_last_lines(&input, 10);
        assert!(out.contains("110 earlier line(s) elided"));
        assert!(out.contains("line111"));
        assert!(out.contains("line120"));
        assert!(!out.contains("line110\n"));
    }

    #[test]
    fn truncate_zero_lines_returns_empty() {
        assert_eq!(truncate_to_last_lines("anything", 0), "");
    }

    #[test]
    fn combine_streams_concatenates_and_truncates() {
        let stdout: String = (1..=70).map(|i| format!("o{i}\n")).collect();
        let stderr: String = (1..=70).map(|i| format!("e{i}\n")).collect();
        let combined = combine_streams(&stdout, &stderr);
        // 140 lines combined → expect last 80 + elision banner.
        assert!(combined.contains("60 earlier line(s) elided"));
        assert!(combined.contains("e70"));
        assert!(!combined.contains("o1\n"));
    }

    #[test]
    fn outcome_summary_distinguishes_states() {
        let pass = VerifyOutcome {
            exit_code: Some(0),
            output: String::new(),
            success: true,
            cancelled: false,
            timed_out: false,
        };
        assert_eq!(pass.summary(), "verify passed");

        let fail = VerifyOutcome {
            exit_code: Some(101),
            output: "boom".into(),
            success: false,
            cancelled: false,
            timed_out: false,
        };
        assert!(fail.summary().contains("101"));

        let timed = VerifyOutcome {
            exit_code: None,
            output: String::new(),
            success: false,
            cancelled: false,
            timed_out: true,
        };
        assert_eq!(timed.summary(), "verify timed out");

        let cancelled = VerifyOutcome {
            exit_code: None,
            output: String::new(),
            success: false,
            cancelled: true,
            timed_out: false,
        };
        assert_eq!(cancelled.summary(), "verify cancelled");
    }

    #[tokio::test]
    async fn empty_command_is_a_noop_pass() {
        let outcome = run_verify_command("", Arc::new(AtomicBool::new(false))).await;
        assert!(outcome.success);
        assert_eq!(outcome.exit_code, Some(0));
    }

    #[tokio::test]
    async fn cancelled_before_run_returns_cancelled() {
        let cancel = Arc::new(AtomicBool::new(true));
        // Use a portable always-zero command — but cancellation flag is
        // set, so we should never spawn it.
        let outcome = run_verify_command("echo hello", cancel).await;
        assert!(outcome.cancelled);
        assert!(!outcome.success);
    }

    #[tokio::test]
    async fn passing_command_returns_success() {
        // `cmd /C exit 0` on Windows, `sh -c "exit 0"` on Unix — both
        // resolve to a clean status.
        let outcome = run_verify_command("exit 0", Arc::new(AtomicBool::new(false))).await;
        assert!(outcome.success);
        assert_eq!(outcome.exit_code, Some(0));
    }

    #[tokio::test]
    async fn failing_command_returns_failure_with_exit_code() {
        let outcome = run_verify_command("exit 7", Arc::new(AtomicBool::new(false))).await;
        assert!(!outcome.success);
        assert_eq!(outcome.exit_code, Some(7));
    }

    #[test]
    fn format_failure_feedback_includes_command_and_summary() {
        let outcome = VerifyOutcome {
            exit_code: Some(101),
            output: "compile error: foo".into(),
            success: false,
            cancelled: false,
            timed_out: false,
        };
        let text = format_failure_feedback("cargo check --workspace", &outcome);
        assert!(text.contains("cargo check --workspace"));
        assert!(text.contains("exit 101"));
        assert!(text.contains("compile error: foo"));
        assert!(text.contains("Self-verification failed"));
    }
}
