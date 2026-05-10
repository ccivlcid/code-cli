pub(super) mod parser;

use super::config::CliConfig;

pub(super) fn config() -> CliConfig {
    CliConfig {
        build_args: |model, _prompt, low_effort| {
            let mut args = vec![
                "exec".to_string(),
                "--json".to_string(),
                "--ephemeral".to_string(),
            ];
            if !model.is_empty() {
                args.push("-m".to_string());
                args.push(model.to_string());
            }
            // `/pen-edit` deterministic UI-scaffolding turns pass
            // `low_effort=true`; codex CLI exposes any config key via
            // `-c key=value`, so we override the model's reasoning
            // effort downward. Same TTFT/cost rationale as the claude
            // `--effort low` branch — extended reasoning is wasted on
            // a tightly-defined recipe.
            if low_effort {
                args.push("-c".to_string());
                args.push("model_reasoning_effort=\"low\"".to_string());
            }
            args.push("-".to_string());
            args
        },
        prompt_via_stdin: true,
        prompt_via_stdin_file: false,
        include_system_prompt: true,
        context_window: 400_000,
        max_output: 128_000,
    }
}

pub(super) fn apply_permission_args(_permission_mode: &str, args: &mut Vec<String>) {
    // External Codex owns its internal tool loop. Headless approval prompts
    // cannot be answered through this wrapper, and Windows sandbox helpers
    // are unreliable in this child-process path. Run Codex as a trusted
    // child agent instead of claiming code-cli intercepts Codex's tools.
    insert_before_prompt(
        args,
        ["--dangerously-bypass-approvals-and-sandbox".to_string()],
    );
}

fn insert_before_prompt<const N: usize>(args: &mut Vec<String>, inserted: [String; N]) {
    let insert_at = args.len().saturating_sub(1);
    args.splice(insert_at..insert_at, inserted);
}

pub(super) fn context_window(model: &str) -> u32 {
    match model {
        m if m.starts_with("gpt-5.5") => 1_000_000,
        m if m.starts_with("gpt-5.4-mini") => 400_000,
        m if m.starts_with("gpt-5.4-nano") => 400_000,
        m if m.starts_with("gpt-5.4") => 1_000_000,
        m if m.starts_with("gpt-5.2-chat-latest") => 128_000,
        m if m.starts_with("gpt-5.2") => 400_000,
        m if m.starts_with("gpt-5.1") => 400_000,
        _ => 400_000,
    }
}

pub(super) fn max_output_tokens(model: &str) -> u32 {
    match model {
        m if m.starts_with("gpt-5.5") => 128_000,
        m if m.starts_with("gpt-5.4") => 128_000,
        m if m.starts_with("gpt-5.2-chat-latest") => 16_384,
        m if m.starts_with("gpt-5.2-pro") => 128_000,
        m if m.starts_with("gpt-5-pro") => 128_000,
        _ => 128_000,
    }
}
