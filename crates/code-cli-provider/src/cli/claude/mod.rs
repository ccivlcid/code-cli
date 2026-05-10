pub(super) mod parser;

use super::config::CliConfig;

const DEFAULT_MAX_TURNS: u32 = 50;

/// Resolve `--max-turns` from `CODE_CLI_CLAUDE_MAX_TURNS`, falling back to
/// [`DEFAULT_MAX_TURNS`]. Long-running implementation tasks routinely exceed
/// the legacy hard-coded 50, so power users can lift the cap without having
/// to fork the wrapper. Values that don't parse or are zero fall back to the
/// default rather than disabling the safety net entirely.
fn resolve_max_turns() -> u32 {
    std::env::var("CODE_CLI_CLAUDE_MAX_TURNS")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_TURNS)
}

pub(super) fn config() -> CliConfig {
    CliConfig {
        build_args: |model, _prompt, low_effort| {
            // Prompt is delivered via a file-redirected stdin (see
            // `prompt_via_stdin_file` below), NOT as a `-p <prompt>` argument.
            // Long conversations push the encoded prompt past the Windows
            // 32KB CreateProcess command-line limit (OS error 206), which
            // the file-stdin path bypasses entirely.
            let mut args = vec![
                "--print".to_string(),
                "--output-format=stream-json".to_string(),
                "--verbose".to_string(),
                "--no-session-persistence".to_string(),
                "--max-turns".to_string(),
                resolve_max_turns().to_string(),
                // External Claude Code owns its internal tool loop. In
                // headless stream-json mode its permission prompts have no
                // reliable UI path back to code-cli, so this wrapper runs it
                // in trusted child-agent mode and relies on the user's
                // provider choice as the trust boundary.
                "--dangerously-skip-permissions".to_string(),
            ];
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            // `/pen-edit` and other deterministic UI-scaffolding turns
            // pass `low_effort=true` via the bypass marker. Pin claude
            // CLI's effort to `low` for those — the default (medium /
            // high on sonnet/opus) burns 30–60 s of hidden extended
            // thinking before the first token, which dominates TTFT
            // for an otherwise short, well-defined task.
            if low_effort {
                args.push("--effort".to_string());
                args.push("low".to_string());
            }
            args
        },
        prompt_via_stdin: false,
        prompt_via_stdin_file: true,
        include_system_prompt: true,
        context_window: 200_000,
        max_output: 16_000,
    }
}

pub(super) fn apply_permission_args(_permission_mode: &str, _args: &mut Vec<String>) {
    // No-op: `--dangerously-skip-permissions` is hard-coded in `config()`
    // because Claude CLI permission prompts cannot be answered through this
    // headless wrapper. Do not describe this as code-cli intercepting Claude's
    // internal tool calls; wrap-cli providers are trusted external agents.
}

pub(super) fn context_window(model: &str) -> u32 {
    match model {
        m if m.contains("opus-4-7") => 1_000_000,
        m if m.contains("opus") => 200_000,
        m if m.contains("sonnet") => 200_000,
        m if m.contains("haiku") => 200_000,
        _ => 200_000,
    }
}

pub(super) fn max_output_tokens(model: &str) -> u32 {
    match model {
        m if m.contains("opus-4-7") => 64_000,
        m if m.contains("opus-4-6") => 64_000,
        m if m.contains("haiku-4-5") => 32_000,
        m if m.contains("sonnet-4") => 64_000,
        m if m.contains("3-7-sonnet") => 64_000,
        m if m.contains("opus") => 32_000,
        m if m.contains("sonnet") => 32_000,
        m if m.contains("haiku") => 8_192,
        _ => 16_000,
    }
}
