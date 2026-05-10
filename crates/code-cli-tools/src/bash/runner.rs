#[cfg(target_os = "windows")]
use std::sync::OnceLock;
use std::{
    io,
    path::Path,
    process::{ExitStatus, Stdio},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    time::{Instant, MissedTickBehavior},
};

pub(super) const DEFAULT_TIMEOUT_MS: u64 = 120_000;
pub(super) const MAX_TIMEOUT_MS: u64 = 600_000;
pub(super) const MAX_OUTPUT_BYTES: usize = 256 * 1024;

const READ_CHUNK_BYTES: usize = 8 * 1024;
const PROCESS_POLL_MS: u64 = 10;
const TERMINATION_GRACE_MS: u64 = 2_000;

pub(super) struct CommandOutput {
    pub(super) stdout: String,
    pub(super) stderr: String,
    pub(super) exit_code: i32,
    pub(super) output_capped: bool,
    pub(super) timed_out: bool,
    pub(super) timeout_ms: u64,
}

pub(super) async fn execute_command(
    command: &str,
    cwd: &Path,
    timeout_ms: u64,
) -> Result<CommandOutput, io::Error> {
    let child = spawn_shell(command, cwd)?;
    collect_child_output(child, timeout_ms).await
}

fn spawn_shell(command: &str, cwd: &Path) -> Result<Child, io::Error> {
    let mut cmd = build_shell_command(command);
    configure_process_tree(&mut cmd);
    cmd.current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
}

#[cfg(target_os = "windows")]
fn build_shell_command(command: &str) -> Command {
    if let Some(bash) = cached_windows_bash() {
        let mut cmd = Command::new(bash);
        cmd.args(["-c", command]);
        return cmd;
    }
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", command]);
    cmd
}

/// Process-wide cache for the Windows bash interpreter path.
///
/// `find_windows_bash` validates every candidate by spawning `bash -lc
/// "exit 0"` (1-2 s cold-start each, up to 4 candidates), so without
/// this cache every single `Bash` tool invocation paid a 5-8 s setup
/// tax — the dominant fraction of the user-visible "first curl took
/// 13.9 s" lag in `/pen-edit`. The probe runs at most once per process
/// here; subsequent calls return the cached `Option<String>` (None
/// means "no bash on this host, fall back to cmd" — also cached).
#[cfg(target_os = "windows")]
fn cached_windows_bash() -> Option<String> {
    static CACHE: OnceLock<Option<String>> = OnceLock::new();
    CACHE.get_or_init(find_windows_bash).clone()
}

#[cfg(not(target_os = "windows"))]
fn build_shell_command(command: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", command]);
    cmd
}

#[cfg(unix)]
fn configure_process_tree(cmd: &mut Command) {
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn configure_process_tree(_cmd: &mut Command) {}

#[cfg(target_os = "windows")]
fn find_windows_bash() -> Option<String> {
    if let Ok(shell) = std::env::var("SHELL")
        && shell.contains("bash")
        && std::path::Path::new(&shell).exists()
        && is_usable_windows_bash(&shell)
    {
        return Some(shell);
    }
    find_common_windows_bash().or_else(find_path_windows_bash)
}

#[cfg(target_os = "windows")]
fn find_common_windows_bash() -> Option<String> {
    for path in &[
        "C:\\Program Files\\Git\\bin\\bash.exe",
        "C:\\Program Files (x86)\\Git\\bin\\bash.exe",
        "C:\\msys64\\usr\\bin\\bash.exe",
    ] {
        if std::path::Path::new(path).exists() && is_usable_windows_bash(path) {
            return Some(path.to_string());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_path_windows_bash() -> Option<String> {
    let output = std::process::Command::new("where")
        .arg("bash")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .lines()
        .next()
        .filter(|path| !path.is_empty())
        .filter(|path| is_usable_windows_bash(path))
        .map(ToString::to_string)
}

#[cfg(target_os = "windows")]
fn is_usable_windows_bash(path: &str) -> bool {
    std::process::Command::new(path)
        .args(["-lc", "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

async fn collect_child_output(
    mut child: Child,
    timeout_ms: u64,
) -> Result<CommandOutput, io::Error> {
    let mut stdout = take_stdout(&mut child)?;
    let mut stderr = take_stderr(&mut child)?;
    let mut capture = OutputCapture::new(timeout_ms);
    let mut poll = tokio::time::interval(Duration::from_millis(PROCESS_POLL_MS));
    let deadline = tokio::time::sleep(Duration::from_millis(timeout_ms));

    poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
    tokio::pin!(deadline);
    while capture.should_continue() {
        poll_child_status(&mut child, &mut capture.status)?;
        read_next_event(
            &mut child,
            &mut stdout,
            &mut stderr,
            &mut capture,
            &mut poll,
            &mut deadline,
        )
        .await?;
    }

    Ok(capture.into_command_output())
}

async fn read_next_event(
    child: &mut Child,
    stdout: &mut tokio::process::ChildStdout,
    stderr: &mut tokio::process::ChildStderr,
    capture: &mut OutputCapture,
    poll: &mut tokio::time::Interval,
    deadline: &mut std::pin::Pin<&mut tokio::time::Sleep>,
) -> Result<(), io::Error> {
    tokio::select! {
        _ = deadline, if !capture.timed_out => capture.terminate_for_timeout(child)?,
        chunk = read_stream_chunk(stdout), if capture.stdout_open => {
            capture.apply_stdout_chunk(chunk?, child)?;
        }
        chunk = read_stream_chunk(stderr), if capture.stderr_open => {
            capture.apply_stderr_chunk(chunk?, child)?;
        }
        _ = poll.tick() => {}
    }
    Ok(())
}

fn take_stdout(child: &mut Child) -> Result<tokio::process::ChildStdout, io::Error> {
    child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing child stdout pipe"))
}

fn take_stderr(child: &mut Child) -> Result<tokio::process::ChildStderr, io::Error> {
    child
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("missing child stderr pipe"))
}

fn poll_child_status(child: &mut Child, status: &mut Option<ExitStatus>) -> Result<(), io::Error> {
    if status.is_none() {
        *status = child.try_wait()?;
    }
    Ok(())
}

struct OutputCapture {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    remaining: usize,
    stdout_open: bool,
    stderr_open: bool,
    status: Option<ExitStatus>,
    output_capped: bool,
    timed_out: bool,
    timeout_ms: u64,
    termination_started_at: Option<Instant>,
}

impl OutputCapture {
    fn new(timeout_ms: u64) -> Self {
        Self {
            stdout: Vec::new(),
            stderr: Vec::new(),
            remaining: MAX_OUTPUT_BYTES,
            stdout_open: true,
            stderr_open: true,
            status: None,
            output_capped: false,
            timed_out: false,
            timeout_ms,
            termination_started_at: None,
        }
    }

    fn should_continue(&self) -> bool {
        !self.is_complete() && !self.termination_grace_elapsed()
    }

    fn is_complete(&self) -> bool {
        self.status.is_some() && !self.stdout_open && !self.stderr_open
    }

    fn termination_grace_elapsed(&self) -> bool {
        self.termination_started_at
            .is_some_and(|started| started.elapsed() >= Duration::from_millis(TERMINATION_GRACE_MS))
    }

    fn apply_stdout_chunk(
        &mut self,
        chunk: Option<Vec<u8>>,
        child: &mut Child,
    ) -> Result<(), io::Error> {
        self.apply_stream_chunk(chunk, child, StreamName::Stdout)
    }

    fn apply_stderr_chunk(
        &mut self,
        chunk: Option<Vec<u8>>,
        child: &mut Child,
    ) -> Result<(), io::Error> {
        self.apply_stream_chunk(chunk, child, StreamName::Stderr)
    }

    fn apply_stream_chunk(
        &mut self,
        chunk: Option<Vec<u8>>,
        child: &mut Child,
        stream: StreamName,
    ) -> Result<(), io::Error> {
        let Some(chunk) = chunk else {
            self.close_stream(stream);
            return Ok(());
        };
        if self.push_stream_bytes(stream, &chunk) {
            self.terminate_for_output_cap(child)?;
        }
        Ok(())
    }

    fn push_stream_bytes(&mut self, stream: StreamName, bytes: &[u8]) -> bool {
        match stream {
            StreamName::Stdout => push_capped_bytes(&mut self.stdout, bytes, &mut self.remaining),
            StreamName::Stderr => push_capped_bytes(&mut self.stderr, bytes, &mut self.remaining),
        }
    }

    fn close_stream(&mut self, stream: StreamName) {
        match stream {
            StreamName::Stdout => self.stdout_open = false,
            StreamName::Stderr => self.stderr_open = false,
        }
    }

    fn terminate_for_output_cap(&mut self, child: &mut Child) -> Result<(), io::Error> {
        self.output_capped = true;
        self.request_process_tree_termination(child)
    }

    fn terminate_for_timeout(&mut self, child: &mut Child) -> Result<(), io::Error> {
        self.timed_out = true;
        self.request_process_tree_termination(child)
    }

    fn request_process_tree_termination(&mut self, child: &mut Child) -> Result<(), io::Error> {
        if self.termination_started_at.is_none() {
            self.termination_started_at = Some(Instant::now());
            terminate_child_tree(child)?;
        }
        Ok(())
    }

    fn into_command_output(self) -> CommandOutput {
        CommandOutput {
            stdout: String::from_utf8_lossy(&self.stdout).to_string(),
            stderr: String::from_utf8_lossy(&self.stderr).to_string(),
            exit_code: exit_code_from_status(self.status),
            output_capped: self.output_capped,
            timed_out: self.timed_out,
            timeout_ms: self.timeout_ms,
        }
    }
}

enum StreamName {
    Stdout,
    Stderr,
}

async fn read_stream_chunk<R>(reader: &mut R) -> Result<Option<Vec<u8>>, io::Error>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buffer = [0_u8; READ_CHUNK_BYTES];
    let bytes_read = reader.read(&mut buffer).await?;
    if bytes_read == 0 {
        return Ok(None);
    }
    Ok(Some(buffer[..bytes_read].to_vec()))
}

fn push_capped_bytes(capture: &mut Vec<u8>, bytes: &[u8], remaining: &mut usize) -> bool {
    if *remaining == 0 {
        return true;
    }
    let accepted = (*remaining).min(bytes.len());
    capture.extend_from_slice(&bytes[..accepted]);
    *remaining -= accepted;
    accepted < bytes.len() || *remaining == 0
}

fn terminate_child_tree(child: &mut Child) -> Result<(), io::Error> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    if let Some(pid) = child.id() {
        terminate_process_tree(pid);
    }
    if child.try_wait()?.is_none() {
        let _ = child.start_kill();
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn terminate_process_tree(pid: u32) {
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(unix)]
fn terminate_process_tree(pid: u32) {
    let process_group = format!("-{pid}");
    let _ = std::process::Command::new("kill")
        .args(["-TERM", "--", &process_group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = std::process::Command::new("kill")
        .args(["-KILL", "--", &process_group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(any(target_os = "windows", unix)))]
fn terminate_process_tree(_pid: u32) {}

fn exit_code_from_status(status: Option<ExitStatus>) -> i32 {
    status
        .and_then(|status| status.code())
        .unwrap_or(if cfg!(unix) { 128 } else { -1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_capped_bytes_enforces_shared_budget() {
        let mut capture = Vec::new();
        let mut remaining = 5;

        assert!(!push_capped_bytes(&mut capture, b"abc", &mut remaining));
        assert!(push_capped_bytes(&mut capture, b"def", &mut remaining));

        assert_eq!(capture, b"abcde");
        assert_eq!(remaining, 0);
    }

    #[tokio::test]
    async fn execute_command_preserves_small_output() {
        let output = execute_command("echo ok", &std::env::current_dir().unwrap(), 5_000)
            .await
            .unwrap();

        assert_eq!(output.exit_code, 0);
        assert!(!output.output_capped);
        assert!(!output.timed_out);
        assert!(output.stdout.contains("ok"));
    }

    #[tokio::test]
    async fn execute_command_terminates_after_output_cap() {
        let output = execute_command(
            large_output_command(),
            &std::env::current_dir().unwrap(),
            5_000,
        )
        .await
        .unwrap();

        assert!(
            output.output_capped,
            "expected output cap; exit={}, stdout_bytes={}, stderr_bytes={}, stdout={:?}, stderr={:?}",
            output.exit_code,
            output.stdout.len(),
            output.stderr.len(),
            output.stdout,
            output.stderr
        );
        assert!(output.stdout.len() + output.stderr.len() <= MAX_OUTPUT_BYTES);
    }

    #[tokio::test]
    async fn execute_command_times_out_without_outer_timeout_wrapper() {
        let output = execute_command(sleep_command(), &std::env::current_dir().unwrap(), 100)
            .await
            .unwrap();

        assert!(output.timed_out);
    }

    #[tokio::test]
    async fn timeout_terminates_background_process_before_marker_write() {
        let marker = temp_marker_path();
        let command = background_marker_command(&marker);
        let _ = std::fs::remove_file(&marker);

        let output = execute_command(&command, &std::env::current_dir().unwrap(), 100)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(1_200)).await;

        assert!(output.timed_out);
        assert!(
            !marker.exists(),
            "background process survived timeout cleanup"
        );
    }

    fn temp_marker_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("code-cli-bash-{}.txt", uuid::Uuid::new_v4()))
    }

    #[cfg(target_os = "windows")]
    fn large_output_command() -> &'static str {
        "powershell.exe -NoProfile -EncodedCommand WwBDAG8AbgBzAG8AbABlAF0AOgA6AE8AdQB0AC4AVwByAGkAdABlACgAWwBzAHQAcgBpAG4AZwBdADoAOgBuAGUAdwAoACcAeAAnACwAMwAwADAAMAAwADAAKQApAA=="
    }

    #[cfg(not(target_os = "windows"))]
    fn large_output_command() -> &'static str {
        "yes x"
    }

    #[cfg(target_os = "windows")]
    fn sleep_command() -> &'static str {
        "powershell -NoProfile -Command \"Start-Sleep -Seconds 5\""
    }

    #[cfg(not(target_os = "windows"))]
    fn sleep_command() -> &'static str {
        "sleep 5"
    }

    #[cfg(target_os = "windows")]
    fn background_marker_command(marker: &Path) -> String {
        let marker = marker.display().to_string().replace('\'', "''");
        format!(
            "powershell -NoProfile -Command \"Start-Process powershell -ArgumentList '-NoProfile','-Command','Start-Sleep -Milliseconds 800; Set-Content -LiteralPath ''{}'' -Value leaked'; Start-Sleep -Seconds 5\"",
            marker
        )
    }

    #[cfg(not(target_os = "windows"))]
    fn background_marker_command(marker: &Path) -> String {
        format!(
            "(sleep 1; printf leaked > '{}') & sleep 5",
            marker.display().to_string().replace('\'', "'\\''")
        )
    }
}
