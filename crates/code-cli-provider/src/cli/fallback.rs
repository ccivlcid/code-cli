use super::config::CliConfig;

pub(super) fn config() -> CliConfig {
    CliConfig {
        build_args: |_, prompt, _low_effort| vec![prompt.to_string()],
        prompt_via_stdin: false,
        prompt_via_stdin_file: false,
        include_system_prompt: true,
        context_window: 100_000,
        max_output: 8_000,
    }
}
