pub(super) mod parser;

use super::config::CliConfig;

/// Resolve whether code-cli's system prompt should be sent to gemini's WRAP CLI.
///
/// Default is now `true` so user-specific extras (project memory, active
/// skills, language preference, project_config persona) survive the WRAP
/// boundary. Power users who hit historical first-token latency can opt back
/// out with `CODE_CLI_GEMINI_OMIT_SYSTEM_PROMPT=1`.
fn should_include_system_prompt() -> bool {
    !std::env::var("CODE_CLI_GEMINI_OMIT_SYSTEM_PROMPT")
        .ok()
        .map(|raw| {
            let v = raw.trim();
            v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false)
}

/// Gemini CLI config. The prompt is sent via stdin rather than a `-p` argument
/// because the npm-installed `gemini.cmd` Windows shim re-enters `cmd.exe`,
/// and the runtime validator blocks `cmd.exe` metacharacters (notably `\n`)
/// in arguments to defend against CVE-2024-24576. Since
/// `CliProvider::build_cli_prompt` always prepends `[System: ...]\n\n` when
/// `include_system_prompt` is set, prompt-as-arg would deterministically fail
/// on Windows. Routing the prompt through stdin sidesteps the cmd.exe parser
/// entirely.
pub(super) fn config() -> CliConfig {
    CliConfig {
        // Gemini CLI exposes no thinking/effort flag, so the
        // `low_effort` hint is delivered via the prompt body's
        // "Answer directly..." directive instead. Vendor build_args
        // ignores it.
        build_args: |model, _prompt, _low_effort| {
            let mut args = vec![
                "--output-format=stream-json".to_string(),
                // gemini 0.40+ refuses to run headless in an "untrusted"
                // workspace and exits 55 with a stderr pointing at
                // https://geminicli.com/docs/cli/trusted-folders/. code-cli
                // already runs in a cwd the user explicitly chose (or
                // launched the binary from), so we opt into per-session
                // trust rather than asking the user to pre-trust every
                // project they open.
                "--skip-trust".to_string(),
                // External Gemini owns its internal tool loop. In headless
                // stream-json mode its approval prompts do not route back to
                // code-cli, so this wrapper runs Gemini as a trusted child
                // agent and lets the provider choice be the trust boundary.
                "--yolo".to_string(),
            ];
            // Do not add `--include-directories` by default. Pointing Gemini
            // at a drive root (for example `C:\`) makes even tiny prompts pay
            // workspace discovery and permission-warning costs before the
            // first stream-json event. code-cli already launches the CLI in the
            // selected cwd and owns its own path-safety layer.
            if !model.is_empty() {
                args.push("-m".to_string());
                args.push(model.to_string());
            }
            // `-p` switches gemini from its interactive
            // default to non-interactive (headless) mode; gemini then appends
            // anything received on stdin to this prompt. Gemini 0.41 rejects
            // an empty argv value after `-p` on Windows shims, so use a single
            // space as the inert prompt prefix. Without `-p` the CLI enters
            // interactive mode and echoes stdin back as a user message instead
            // of producing an assistant response.
            args.push("-p".to_string());
            args.push(" ".to_string());
            args
        },
        prompt_via_stdin: true,
        prompt_via_stdin_file: false,
        // Gemini CLI injects its own coding-agent system prompt and tool
        // schema, so code-cli's prompt does duplicate baseline guidance. The
        // duplication cost is roughly 14 KB of text — within range of what
        // claude/codex WRAP also forward without measurable latency impact.
        // Sending code-cli's prompt is the only way for project memory,
        // active skills, language preference, and project persona to reach
        // gemini WRAP turns; silently dropping them was a worse default.
        // Opt-out via `CODE_CLI_GEMINI_OMIT_SYSTEM_PROMPT=1`.
        include_system_prompt: should_include_system_prompt(),
        context_window: 1_048_576,
        max_output: 65_536,
    }
}
