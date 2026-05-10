use super::config::CliConfig;

/// Cursor `agent` CLI config. The model is hard-pinned to `auto` so the
/// Cursor side picks the routing model itself; code-cli-side model choices
/// are intentionally ignored to avoid passing names Cursor doesn't recognise.
pub(super) fn config() -> CliConfig {
    CliConfig {
        build_args: |_model, prompt, _low_effort| {
            vec![
                "--print".to_string(),
                "--output-format=stream-json".to_string(),
                "--force".to_string(),
                "--model".to_string(),
                "auto".to_string(),
                "-p".to_string(),
                prompt.to_string(),
            ]
        },
        prompt_via_stdin: false,
        prompt_via_stdin_file: false,
        include_system_prompt: true,
        context_window: 200_000,
        max_output: 16_000,
    }
}
