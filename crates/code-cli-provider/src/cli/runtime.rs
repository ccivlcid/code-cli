use std::path::Path;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStderr, ChildStdout, Command};

use crate::traits::StreamResult;
use crate::types::{ProviderError, StopReason, StreamEvent};

use super::command::resolve_command;
use super::config::CliConfig;
use super::parser::parse_cli_json_event_with_state;
use super::prompt_file;
use super::telemetry::CliParserState;

pub(super) fn spawn_cli_stream(
    binary: &str,
    config: &CliConfig,
    prompt: String,
    args: Vec<String>,
    cwd: Option<&Path>,
) -> Result<StreamResult, ProviderError> {
    // Anchor for the per-turn timing breakdown. Captured here so the
    // `first_stdout_line` and `first_text_delta` info logs in
    // `cli_event_stream` measure from the same point — the moment we
    // finished prompt compose and started spawning the subprocess.
    // See `tracing` target `code-cli::cli::timing`.
    let timing_anchor = std::time::Instant::now();
    let prompt_bytes = prompt.len();

    let resolved = resolve_command(binary);
    if resolved.uses_cmd_shim {
        validate_args_for_cmd_shim(&args, binary)?;
    }
    log_spawn(binary, &args);

    // When the CLI delivers prompt via a file-redirected stdin, materialize
    // the prompt to disk BEFORE spawning so the resulting `std::fs::File`
    // can be handed to the child as its stdin handle. This is the path that
    // bypasses the Windows 32KB command-line limit for long Claude prompts.
    let stdin_file = if config.prompt_via_stdin_file {
        Some(write_prompt_for_stdin(binary, &prompt)?)
    } else {
        None
    };

    let mut child = spawn_child(binary, config, &args, cwd, stdin_file)?;
    tracing::info!(
        target: "code-cli::cli::timing",
        binary = %binary,
        prompt_bytes,
        spawn_ms = timing_anchor.elapsed().as_millis() as u64,
        "subprocess spawned",
    );
    let stdout = take_stdout(&mut child)?;
    let stderr = take_stderr(&mut child)?;
    let stdin_error = Arc::new(Mutex::new(None));

    if config.prompt_via_stdin {
        spawn_stdin_writer(&mut child, binary, prompt, &stdin_error)?;
    }

    let stderr_lines = spawn_stderr_reader(stderr);
    Ok(cli_event_stream(
        binary.to_string(),
        child,
        stdout,
        stdin_error,
        stderr_lines,
        timing_anchor,
    ))
}

fn write_prompt_for_stdin(binary: &str, prompt: &str) -> Result<std::fs::File, ProviderError> {
    let path = prompt_file::write_prompt_file(prompt).map_err(|err| {
        ProviderError::Other(format!(
            "Failed to write prompt file for '{binary}' under ~/.code-cli/.tmp: {err}"
        ))
    })?;
    tracing::debug!(
        "CLI prompt for '{binary}' written to {} ({} bytes)",
        path.display(),
        prompt.len()
    );
    prompt_file::open_for_stdin(&path).map_err(|err| {
        ProviderError::Other(format!(
            "Failed to reopen prompt file '{}' for stdin redirection: {err}",
            path.display()
        ))
    })
}

fn spawn_child(
    binary: &str,
    config: &CliConfig,
    args: &[String],
    cwd: Option<&Path>,
    stdin_file: Option<std::fs::File>,
) -> Result<Child, ProviderError> {
    let mut cmd = command_for_args(binary, args);
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let stdin_setting = if let Some(file) = stdin_file {
        // OS-level redirection: child reads its stdin straight from the
        // file handle, so the prompt never appears on the command line and
        // cmd.exe shim quoting rules do not apply.
        std::process::Stdio::from(file)
    } else if config.prompt_via_stdin {
        std::process::Stdio::piped()
    } else {
        std::process::Stdio::null()
    };
    cmd.stdin(stdin_setting)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|err| spawn_error(binary, err))
}

fn command_for_args(binary: &str, args: &[String]) -> Command {
    let resolved = resolve_command(binary);
    if resolved.uses_cmd_shim {
        let mut cmd = Command::new("cmd");
        cmd.arg("/C")
            .arg(&resolved.executable)
            .args(&resolved.prefix_args)
            .args(args);
        return cmd;
    }

    let mut cmd = Command::new(&resolved.executable);
    cmd.args(&resolved.prefix_args);
    cmd.args(args);
    cmd
}

/// Reject argument values that would be re-interpreted by `cmd.exe` when the
/// resolved binary is a `.cmd`/`.bat` shim. Forwarding e.g. `&`, `|`, `^`,
/// `"`, `<`, `>`, `\r`, or `\n` through `cmd /C <shim> <args>` lets cmd.exe
/// parse them as separators or redirections after the shim's own quoting.
fn validate_args_for_cmd_shim(args: &[String], binary: &str) -> Result<(), ProviderError> {
    const FORBIDDEN: &[char] = &['&', '|', '^', '"', '<', '>', '\r', '\n'];
    for arg in args {
        if let Some(bad) = arg.chars().find(|c| FORBIDDEN.contains(c)) {
            return Err(ProviderError::Other(format!(
                "Refusing to spawn '{binary}' (Windows .cmd/.bat shim) with argument \
                 containing cmd.exe metacharacter {bad:?}; this would be re-parsed by cmd.exe \
                 (CVE-2024-24576 class). Reconfigure the provider to point at the underlying \
                 .exe directly."
            )));
        }
    }
    Ok(())
}

fn take_stdout(child: &mut Child) -> Result<ChildStdout, ProviderError> {
    child
        .stdout
        .take()
        .ok_or_else(|| ProviderError::Other("Failed to capture stdout".to_string()))
}

fn take_stderr(child: &mut Child) -> Result<ChildStderr, ProviderError> {
    child
        .stderr
        .take()
        .ok_or_else(|| ProviderError::Other("Failed to capture stderr".to_string()))
}

fn spawn_stdin_writer(
    child: &mut Child,
    binary: &str,
    prompt: String,
    stdin_error: &Arc<Mutex<Option<String>>>,
) -> Result<(), ProviderError> {
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| ProviderError::Other(format!("Failed to open stdin for {binary} CLI")))?;
    let stdin_error = Arc::clone(stdin_error);
    tokio::spawn(async move {
        if let Err(err) = stdin.write_all(prompt.as_bytes()).await {
            record_stdin_error(&stdin_error, err.to_string());
            return;
        }
        if let Err(err) = stdin.shutdown().await {
            record_stdin_error(&stdin_error, err.to_string());
        }
    });
    Ok(())
}

fn spawn_stderr_reader(stderr: ChildStderr) -> Arc<Mutex<Vec<String>>> {
    let stderr_lines = Arc::new(Mutex::new(Vec::new()));
    let stderr_capture = Arc::clone(&stderr_lines);
    tokio::spawn(async move {
        let reader = tokio::io::BufReader::new(stderr);
        let mut lines = reader.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            tracing::debug!("CLI stderr: {}", line);
            capture_stderr_line(&stderr_capture, line);
        }
    });
    stderr_lines
}

fn cli_event_stream(
    binary: String,
    mut child: Child,
    stdout: ChildStdout,
    stdin_error: Arc<Mutex<Option<String>>>,
    stderr_lines: Arc<Mutex<Vec<String>>>,
    timing_anchor: std::time::Instant,
) -> StreamResult {
    Box::pin(async_stream::stream! {
        let mut lines = tokio::io::BufReader::new(stdout).lines();
        let mut line_count = 0u32;
        let mut emitted_output = false;
        let mut first_stdout_logged = false;
        let mut first_delta_logged = false;
        let mut parser_state = CliParserState::default();

        tracing::debug!("CLI stream reader started");
        while let Ok(Some(line)) = lines.next_line().await {
            if !first_stdout_logged {
                tracing::info!(
                    target: "code-cli::cli::timing",
                    binary = %binary,
                    elapsed_ms = timing_anchor.elapsed().as_millis() as u64,
                    "first stdout line from subprocess",
                );
                first_stdout_logged = true;
            }
            line_count += 1;
            for event in events_from_line(&binary, line, &mut parser_state) {
                let is_delta = is_non_empty_text_delta(&event);
                if is_delta && !first_delta_logged {
                    tracing::info!(
                        target: "code-cli::cli::timing",
                        binary = %binary,
                        elapsed_ms = timing_anchor.elapsed().as_millis() as u64,
                        "first text_delta event",
                    );
                    first_delta_logged = true;
                }
                emitted_output |= is_delta;
                yield Ok(event);
            }
        }

        tracing::debug!("CLI stream reader finished ({} lines)", line_count);
        for event in completion_events(&binary, &mut child, emitted_output, &stdin_error, &stderr_lines).await {
            yield Ok(event);
        }
        yield Ok(StreamEvent::MessageStop {
            stop_reason: StopReason::EndTurn,
        });
    })
}

pub(super) fn events_from_line(
    binary: &str,
    line: String,
    parser_state: &mut CliParserState,
) -> Vec<StreamEvent> {
    let line = line.trim();
    if line.is_empty() {
        return Vec::new();
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
        maybe_log_cli_json_line(binary, line);
        return json_events(binary, &json, parser_state);
    }
    // Recover JSON from a line where the CLI emitted an unprefixed warning
    // (e.g. gemini's "MCP issues detected. ..." printed without a trailing
    // newline before the first stream-json event). Try parsing from the first
    // `{` so the warning text is dropped instead of dumped to chat as raw
    // output.
    if let Some(start) = line.find('{')
        && start > 0
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&line[start..])
    {
        maybe_log_cli_json_line(binary, &line[start..]);
        return json_events(binary, &json, parser_state);
    }
    raw_text_event(line)
}

fn maybe_log_cli_json_line(binary: &str, line: &str) {
    let Ok(path) = std::env::var("CODE_CLI_CLI_JSON_LOG") else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }
    let result = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| {
            use std::io::Write;
            writeln!(file, "{binary}\t{line}")
        });
    if let Err(err) = result {
        tracing::debug!("Failed to write CLI JSON log {}: {}", path, err);
    }
}

fn json_events(
    binary: &str,
    json: &serde_json::Value,
    parser_state: &mut CliParserState,
) -> Vec<StreamEvent> {
    let event_type = json.get("type").and_then(|v| v.as_str()).unwrap_or("?");
    tracing::debug!("CLI event: type={}", event_type);
    parse_cli_json_event_with_state(binary, json, parser_state)
}

fn raw_text_event(line: &str) -> Vec<StreamEvent> {
    tracing::debug!("CLI raw text: {}", preview_chars(line, 100));
    vec![StreamEvent::TextDelta {
        text: format!("{line}\n"),
    }]
}

async fn completion_events(
    binary: &str,
    child: &mut Child,
    emitted_output: bool,
    stdin_error: &Arc<Mutex<Option<String>>>,
    stderr_lines: &Arc<Mutex<Vec<String>>>,
) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    push_stdin_error(binary, stdin_error, &mut events);
    let stderr_summary = stderr_summary(stderr_lines);
    push_exit_event(binary, child.wait().await, &stderr_summary, &mut events);
    if !emitted_output {
        push_no_stdout_event(binary, &stderr_summary, &mut events);
    }
    events
}

fn push_no_stdout_event(binary: &str, stderr_summary: &str, events: &mut Vec<StreamEvent>) {
    if stderr_summary.is_empty() {
        events.push(StreamEvent::Error(format!(
            "{binary} CLI produced no stdout; token usage and response text are unavailable."
        )));
        return;
    }
    events.push(StreamEvent::Error(format!(
        "{binary} CLI produced no stdout. stderr: {stderr_summary}"
    )));
}

fn push_exit_event(
    binary: &str,
    status: std::io::Result<std::process::ExitStatus>,
    stderr_summary: &str,
    events: &mut Vec<StreamEvent>,
) {
    match status {
        Ok(status) if !status.success() => events.push(StreamEvent::Error(exit_detail(
            binary,
            &status,
            stderr_summary,
        ))),
        Err(err) => events.push(StreamEvent::Error(format!(
            "Failed to wait for {binary} CLI: {err}"
        ))),
        _ => {}
    }
}

fn exit_detail(binary: &str, status: &std::process::ExitStatus, stderr_summary: &str) -> String {
    if stderr_summary.is_empty() {
        format!("{binary} CLI exited with {status}")
    } else {
        format!("{binary} CLI exited with {status}. stderr: {stderr_summary}")
    }
}

fn push_stdin_error(
    binary: &str,
    stdin_error: &Arc<Mutex<Option<String>>>,
    events: &mut Vec<StreamEvent>,
) {
    if let Some(error) = take_stdin_error(stdin_error) {
        events.push(StreamEvent::Error(format!(
            "Failed to send prompt to {binary} CLI stdin: {error}"
        )));
    }
}

fn is_non_empty_text_delta(event: &StreamEvent) -> bool {
    matches!(event, StreamEvent::TextDelta { text } if !text.is_empty())
}

fn stderr_summary(stderr_lines: &Arc<Mutex<Vec<String>>>) -> String {
    let Ok(lines) = stderr_lines.lock() else {
        return String::new();
    };
    lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn take_stdin_error(stdin_error: &Arc<Mutex<Option<String>>>) -> Option<String> {
    stdin_error.lock().ok().and_then(|mut err| err.take())
}

fn capture_stderr_line(stderr_lines: &Arc<Mutex<Vec<String>>>, line: String) {
    if let Ok(mut captured) = stderr_lines.lock()
        && captured.len() < 40
    {
        captured.push(line);
    }
}

fn record_stdin_error(stdin_error: &Arc<Mutex<Option<String>>>, error: String) {
    if let Ok(mut captured) = stdin_error.lock() {
        *captured = Some(error);
    }
}

fn log_spawn(binary: &str, args: &[String]) {
    tracing::info!("Spawning CLI: {} {}", binary, args_for_log(args));
}

fn args_for_log(args: &[String]) -> String {
    args.iter()
        .map(|arg| arg_for_log(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

fn arg_for_log(arg: &str) -> String {
    if arg.contains(' ') || arg.chars().count() > 50 {
        format!("\"{}...\"", preview_chars(arg, 40))
    } else {
        arg.to_string()
    }
}

fn preview_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn spawn_error(binary: &str, err: std::io::Error) -> ProviderError {
    ProviderError::Other(format!(
        "Failed to spawn '{binary}': {err}. Is it installed and in PATH?"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_stdout_event_reports_missing_cli_output() {
        let mut events = Vec::new();

        push_no_stdout_event("codex", "", &mut events);

        assert!(matches!(
            events.as_slice(),
            [StreamEvent::Error(message)]
                if message.contains("codex CLI produced no stdout")
                    && message.contains("token usage")
        ));
    }
}
