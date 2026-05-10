//! CLI surface for the `code-cli` binary: clap definitions, headless-mode
//! resolution helpers, and provider override plumbing.
//!
//! Lives in its own module so `main.rs` only has to compose the runtime —
//! per the project's 500-line file budget — without losing the test suite
//! that exercises argument parsing.

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::Path;

use code_cli_core::AppConfig;

#[derive(Parser)]
#[command(name = "code-cli", version, about = "code-cli")]
pub(crate) struct Cli {
    /// Non-interactive mode (output only)
    #[arg(long)]
    pub(crate) print: bool,

    /// Initial prompt. With `--print` you may also pass `-p` with no value
    /// (the ACP proxy uses this convention) and pipe the prompt over
    /// stdin instead.
    #[arg(short = 'p', long, num_args = 0..=1, default_missing_value = "")]
    pub(crate) prompt: Option<String>,

    /// Attach an image to the prompt (print mode only). PNG/JPG/GIF/WEBP.
    /// May be repeated, e.g. `--image a.png --image b.jpg`.
    #[arg(long = "image")]
    pub(crate) images: Vec<std::path::PathBuf>,

    /// Print-mode stdout shape. `text` (default) emits human-readable output.
    /// `stream-json` emits one NDJSON event per line in the Claude Code
    /// `stream-json` format — used by the pen-pwa dashboard ACP proxy
    /// and any caller that wants to consume output programmatically.
    #[arg(long = "output-format", value_parser = ["text", "stream-json"], default_value = "text")]
    pub(crate) output_format: String,

    /// Model override
    #[arg(long, short)]
    pub(crate) model: Option<String>,

    /// Provider override (anthropic, openai, gemini, cursor, custom)
    #[arg(long)]
    pub(crate) provider: Option<String>,

    /// Disable the diff-approval gate (auto-apply Write/Edit without prompting).
    /// Overrides project config and runtime defaults.
    #[arg(long)]
    pub(crate) auto_approve: bool,

    /// Subcommand
    #[command(subcommand)]
    pub(crate) command: Option<Commands>,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Run headlessly and persist session context for later resume
    Exec(ExecArgs),
    /// Start API server
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value = "3100")]
        port: u16,
        /// Bearer token required on every request. Required when --host is
        /// non-loopback. Falls back to the CODE_CLI_AUTH_TOKEN env var.
        #[arg(long)]
        auth_token: Option<String>,
    },
    /// Install code-cli to PATH (~/.cargo/bin)
    Install,
    /// Run the Tauri webview shell that hosts the pen-pwa dashboard.
    /// Internal subcommand — `dashboard::open_dashboard` invokes it as a
    /// child process so the webview lives outside the TUI's tokio main.
    /// Only present when built with `--features tauri`.
    #[cfg(feature = "tauri")]
    PenShell {
        /// Dashboard URL (typically the running pen-server).
        #[arg(long)]
        url: String,
    },
}

#[derive(Parser)]
pub(crate) struct ExecArgs {
    /// Headless subcommand. Omit to start a new persisted headless session.
    #[command(subcommand)]
    pub(crate) command: Option<ExecCommands>,

    /// Prompt for a new persisted headless session. If omitted, stdin is used.
    #[arg(trailing_var_arg = true)]
    pub(crate) prompt: Vec<String>,
}

#[derive(Subcommand)]
pub(crate) enum ExecCommands {
    /// Resume a saved session by id, or use `last` / `--last`
    Resume(ExecResumeArgs),
}

#[derive(Parser)]
pub(crate) struct ExecResumeArgs {
    /// Resume the most recently updated saved session
    #[arg(long)]
    pub(crate) last: bool,

    /// Include sessions from other working directories when resolving `last`
    #[arg(long)]
    pub(crate) all: bool,

    /// Either: SESSION_ID PROMPT..., `last` PROMPT..., or with --last: PROMPT...
    #[arg(trailing_var_arg = true)]
    pub(crate) args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeadlessSessionPolicy {
    OneShot,
    NewPersistent,
    Resume { id: String },
}

impl HeadlessSessionPolicy {
    pub(crate) fn should_persist(&self) -> bool {
        !matches!(self, Self::OneShot)
    }
}

pub(crate) fn validate_cli_usage(cli: &Cli) -> std::result::Result<(), &'static str> {
    let is_exec = matches!(cli.command, Some(Commands::Exec(_)));
    if !cli.print && !is_exec && !cli.images.is_empty() {
        return Err("--image can only be used with --print or exec");
    }
    // --print used to require -p VALUE. We now also accept a bare -p (or
    // -p with empty string) and fall back to reading the prompt from
    // stdin — matching the convention pen-pwa's ACP proxy uses to
    // pipe a prompt without URL-encoding it.
    Ok(())
}

pub(crate) struct ExecRequest {
    pub(crate) prompt: Option<String>,
    pub(crate) session_policy: HeadlessSessionPolicy,
}

pub(crate) fn resolve_exec_request(exec: ExecArgs, cwd: &Path) -> Result<ExecRequest> {
    match exec.command {
        None => Ok(ExecRequest {
            prompt: join_prompt_args(exec.prompt),
            session_policy: HeadlessSessionPolicy::NewPersistent,
        }),
        Some(ExecCommands::Resume(args)) => resolve_exec_resume_request(args, cwd),
    }
}

fn resolve_exec_resume_request(args: ExecResumeArgs, cwd: &Path) -> Result<ExecRequest> {
    resolve_exec_resume_request_inner(args, |include_all| latest_session_id(cwd, include_all))
}

fn resolve_exec_resume_request_inner<F>(args: ExecResumeArgs, mut latest: F) -> Result<ExecRequest>
where
    F: FnMut(bool) -> Result<String>,
{
    let (session_id, prompt_args) = if args.last {
        (latest(args.all)?, args.args)
    } else if matches!(args.args.first().map(String::as_str), Some("last")) {
        (latest(args.all)?, args.args[1..].to_vec())
    } else {
        let Some(session_id) = args.args.first() else {
            anyhow::bail!("exec resume requires a session id, `last`, or `--last`");
        };
        (session_id.clone(), args.args[1..].to_vec())
    };

    Ok(ExecRequest {
        prompt: join_prompt_args(prompt_args),
        session_policy: HeadlessSessionPolicy::Resume { id: session_id },
    })
}

#[cfg(test)]
fn resolve_exec_resume_request_with_latest(
    args: ExecResumeArgs,
    latest_id: String,
) -> Result<ExecRequest> {
    resolve_exec_resume_request_inner(args, |_| Ok(latest_id.clone()))
}

fn latest_session_id(cwd: &Path, include_all: bool) -> Result<String> {
    let cwd = cwd.display().to_string();
    code_cli_core::Session::list()?
        .into_iter()
        .find(|session| include_all || session.cwd == cwd)
        .map(|session| session.id)
        .ok_or_else(|| {
            if include_all {
                anyhow::anyhow!("No saved sessions found")
            } else {
                anyhow::anyhow!(
                    "No saved sessions found for {}. Use `--all` to search every cwd.",
                    cwd
                )
            }
        })
}

fn join_prompt_args(args: Vec<String>) -> Option<String> {
    (!args.is_empty()).then(|| args.join(" "))
}

pub(crate) fn apply_provider_override(
    config: &mut AppConfig,
    provider_name: &str,
) -> std::result::Result<(), String> {
    if !code_cli_core::config::KNOWN_PROVIDERS.contains(&provider_name) {
        return Err(format!(
            "Unknown provider '{}'. Available: {}",
            provider_name,
            provider_choices()
        ));
    }
    config.provider.default = provider_name.to_string();
    config.provider.get_or_create(provider_name);
    Ok(())
}

fn provider_choices() -> String {
    code_cli_core::config::KNOWN_PROVIDERS.join(", ")
}

/// Read an env var as a truthy switch. Empty / unset / `0` / `false` /
/// `off` all mean false; anything else is true.
pub(crate) fn env_truthy(key: &str) -> bool {
    match std::env::var(key) {
        Ok(v) => {
            let v = v.trim().to_ascii_lowercase();
            !matches!(v.as_str(), "" | "0" | "false" | "off" | "no")
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn print_mode_without_prompt_is_valid_so_stdin_can_supply_it() {
        // The ACP proxy spawns `code-cli --print --output-format stream-json -p`
        // (no value after `-p`) and pipes the prompt over stdin. The CLI
        // parser must accept that shape; run_print_mode then reads stdin.
        let cli = Cli::try_parse_from(["code-cli", "--print"]).expect("parse cli");
        assert_eq!(validate_cli_usage(&cli), Ok(()));

        let cli = Cli::try_parse_from(["code-cli", "--print", "-p"]).expect("parse cli");
        assert_eq!(validate_cli_usage(&cli), Ok(()));
        assert_eq!(cli.prompt.as_deref(), Some(""));
    }

    #[test]
    fn print_mode_accepts_prompt_and_images() {
        let cli =
            Cli::try_parse_from(["code-cli", "--print", "-p", "describe", "--image", "a.png"])
                .expect("parse cli");

        assert_eq!(validate_cli_usage(&cli), Ok(()));
    }

    #[test]
    fn exec_mode_accepts_images() {
        let cli = Cli::try_parse_from(["code-cli", "--image", "a.png", "exec", "describe"])
            .expect("parse cli");

        assert_eq!(validate_cli_usage(&cli), Ok(()));
    }

    #[test]
    fn image_flag_requires_headless_mode() {
        let cli = Cli::try_parse_from(["code-cli", "--image", "a.png", "-p", "describe"])
            .expect("parse cli");

        assert_eq!(
            validate_cli_usage(&cli),
            Err("--image can only be used with --print or exec")
        );
    }

    #[test]
    fn exec_resume_last_treats_remaining_args_as_prompt() {
        let args = ExecResumeArgs {
            last: true,
            all: false,
            args: vec!["Fix".into(), "bug".into()],
        };

        let request = resolve_exec_resume_request_with_latest(args, "session-1".to_string())
            .expect("resume request");

        assert_eq!(request.prompt.as_deref(), Some("Fix bug"));
        assert_eq!(
            request.session_policy,
            HeadlessSessionPolicy::Resume {
                id: "session-1".into()
            }
        );
    }

    #[test]
    fn custom_provider_override_creates_custom_entry() {
        let mut config = AppConfig::default();

        apply_provider_override(&mut config, "custom").expect("custom provider");

        assert_eq!(config.provider.default, "custom");
        let custom = config.provider.custom.expect("custom provider");
        assert_eq!(custom.mode, "api");
        assert_eq!(custom.base_url, None);
    }

    #[test]
    fn unknown_provider_error_lists_only_real_providers() {
        let mut config = AppConfig::default();
        let err = apply_provider_override(&mut config, "missing").expect_err("unknown provider");

        assert!(err.contains("Unknown provider 'missing'"));
        assert!(err.contains("custom"));
        assert!(!err.contains("lmstudio"));
    }
}
