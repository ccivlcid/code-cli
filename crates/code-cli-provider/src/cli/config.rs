/// Per-CLI runtime configuration. Defined here as a shared shape so each
/// CLI module under `cli_provider/cli/` can construct one independently.
pub(super) struct CliConfig {
    /// Build the argv for the CLI subprocess. `low_effort` is `true`
    /// when the current prompt is a `/pen-edit` hidden submit (signal:
    /// `BYPASS_SYSTEM_PROMPT_MARKER` was present in the user prompt) —
    /// vendors that expose a reasoning/effort flag should turn it down
    /// for these calls. Other prompts get `false` and the vendor's
    /// default effort applies.
    pub(super) build_args: fn(model: &str, prompt: &str, low_effort: bool) -> Vec<String>,
    /// Send prompt through an in-memory stdin pipe (`Stdio::piped()` + a
    /// writer task). Mutually exclusive with `prompt_via_stdin_file`.
    pub(super) prompt_via_stdin: bool,
    /// Write the prompt to a file under `~/.code-cli/.tmp/` first, then
    /// redirect the child's stdin from that file. Use this for CLIs that
    /// would otherwise hit the Windows 32KB command-line limit when prompt
    /// is passed as an argument (Claude with long conversations). The file
    /// path is never visible to the child as an argument — only as its
    /// stdin handle — so cmd.exe shim quoting rules do not apply.
    pub(super) prompt_via_stdin_file: bool,
    pub(super) include_system_prompt: bool,
    pub(super) context_window: u32,
    pub(super) max_output: u32,
}
