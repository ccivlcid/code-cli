//! `/verify` — manually trigger the configured `[verify]` command without
//! waiting for the next file-mutating turn. Surfaces the summary and the
//! tail of stdout/stderr to the user; never auto-feedbacks the model
//! (manual mode == observation only).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use code_cli_core::verify::run_verify_command;

use crate::*;

pub(super) fn cmd_verify(app: &mut App, _arg: &str) {
    let verify_cfg = app.engine.project_config.verify.clone();
    let command = verify_cfg.command.trim().to_string();
    if command.is_empty() {
        app.push_system_msg(
            "No verify command configured. Set [verify].command in \
             .code-cli/project.toml (e.g. \"cargo check --workspace\")."
                .to_string(),
        );
        return;
    }

    // Run on a background task so the TUI stays responsive. Output goes
    // through the system-message channel so it shares formatting with
    // other slash-command output.
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    if app.bg_tasks.general_rx.is_some() {
        app.push_system_msg("Another background task is running.".to_string());
        return;
    }
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_label = format!("Running verify: {}", truncate_for_label(&command));
    let cancel = Arc::new(AtomicBool::new(false));
    tokio::spawn(async move {
        let outcome = run_verify_command(&command, cancel).await;
        let mut body = format!("[verify] {}", outcome.summary());
        let trimmed = outcome.output.trim();
        if !trimmed.is_empty() {
            body.push('\n');
            body.push_str(trimmed);
        }
        let payload = if outcome.success {
            BackgroundResult::ProgressMessage(body)
        } else {
            BackgroundResult::SwarmFailed(body)
        };
        let _ = bg_tx.send(payload);
    });
}

fn truncate_for_label(command: &str) -> String {
    if command.chars().count() <= 60 {
        command.to_string()
    } else {
        let head: String = command.chars().take(60).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_for_label_passes_through_short_ascii() {
        assert_eq!(truncate_for_label("cargo check"), "cargo check");
    }

    #[test]
    fn truncate_for_label_truncates_long_ascii_with_ellipsis() {
        let input = "a".repeat(80);
        let out = truncate_for_label(&input);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), 61);
    }

    #[test]
    fn truncate_for_label_handles_multibyte_without_panicking() {
        // 70 Korean chars × 3 bytes = 210 bytes but only 70 chars: previous
        // byte-slice impl could land mid-char; this verifies char-aware cut.
        let input: String = "한".repeat(70);
        let out = truncate_for_label(&input);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), 61);
    }
}
