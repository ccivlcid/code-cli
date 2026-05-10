//! Dashboard launch surface for the pen-pwa PWA.
//!
//! **Tauri-only.** The OS-browser fallback that previously existed
//! (`CODE_CLI_PEN_USE_BROWSER=1` env opt-out + silent fallback when the
//! Tauri subprocess refused to spawn) has been removed: silent fallback
//! made it impossible for users to tell whether they were looking at the
//! intended Tauri webview or the OS browser, and the `code-cli install`
//! command now always builds with `--features tauri` so a Tauri-capable
//! binary is always available.
//!
//! [`open_dashboard`] spawns `current_exe pen-shell --url <url>` so the
//! webview lives in its own process and the TUI keeps its main thread.
//! All errors (missing `tauri` feature, subprocess spawn refused, mutex
//! poisoning) are surfaced to the caller so the TUI can show them in
//! the chat status feed.
//!
//! See `docs/PEN_TAURI_PLAN.md` §4.2 / §7 for the original design; the
//! browser-fallback paths described there have since been removed.
//!
//! # Lifecycle
//! [`open_dashboard`] keeps the spawned [`PenShell`] in a process-wide slot:
//!
//! - On a second `/pen-edit` while the webview is still alive,
//!   [`open_dashboard`] returns [`DashboardOutcome::ReusedShell`] without
//!   spawning a duplicate process.
//! - When the user closes the webview window, the next call sees a dead
//!   slot and spawns a fresh shell ([`DashboardOutcome::LaunchedShell`]).
//! - On TUI shutdown, the code-cli binary calls [`shutdown_dashboard`] to
//!   kill the child before its own process exits.

use std::process::{Child, Command};
#[cfg(feature = "tauri")]
use std::sync::{Mutex, OnceLock};

/// Result of an [`open_dashboard`] call. The shell itself is owned by the
/// process-wide slot, so callers don't hold a handle — they only learn
/// whether a fresh subprocess was spawned or an existing one was reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardOutcome {
    /// Spawned a fresh Tauri webview subprocess.
    LaunchedShell,
    /// A previous webview is still alive; reused without re-spawning.
    ReusedShell,
}

/// Errors that can come out of [`PenShell::launch`].
#[derive(Debug, thiserror::Error)]
pub enum PenShellError {
    /// Could not locate or spawn the code-cli subprocess.
    #[error("spawn pen-shell subprocess: {0}")]
    Spawn(#[from] std::io::Error),
}

/// Tauri webview subprocess wrapper.
///
/// Implemented as `current_exe pen-shell --url <url>` rather than an
/// in-process Tauri call: tao's event loop must own the OS main thread,
/// and the TUI already does. A child process keeps the lifetimes clean.
pub struct PenShell {
    child: Child,
}

impl PenShell {
    /// Spawn the Tauri webview subprocess pointing at `url`. Returns
    /// immediately; the subprocess takes over its own event loop.
    pub fn launch(url: &str) -> Result<Self, PenShellError> {
        let exe = std::env::current_exe()?;
        let child = Command::new(exe)
            .arg("pen-shell")
            .arg("--url")
            .arg(url)
            .spawn()?;
        Ok(Self { child })
    }

    /// Send SIGKILL / TerminateProcess to the subprocess and reap it.
    /// Idempotent. Equivalent to letting [`PenShell`] go out of scope —
    /// kept for explicit lifecycle control.
    pub fn close(self) {
        // Drop runs and kills the child.
        drop(self);
    }

    /// Non-blocking liveness probe. Returns `true` while the subprocess
    /// is still running, `false` once it has exited (either by user
    /// closing the window or by [`PenShell::close`]).
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for PenShell {
    fn drop(&mut self) {
        // Best-effort cleanup. The OS will reap orphaned children
        // eventually, but killing here keeps the webview from outliving
        // its TUI for normal exits. Errors are swallowed because the only
        // useful response (the child is already gone) is the same as
        // success.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Process-wide slot for the spawned shell. Lazily initialized so
/// non-Tauri builds never construct it.
#[cfg(feature = "tauri")]
fn shell_slot() -> &'static Mutex<Option<PenShell>> {
    static SLOT: OnceLock<Mutex<Option<PenShell>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Open the dashboard via the Tauri webview subprocess.
///
/// Order of operations:
/// 1. If a previous shell is still alive, return
///    [`DashboardOutcome::ReusedShell`] without re-spawning.
/// 2. Otherwise spawn a fresh subprocess and return
///    [`DashboardOutcome::LaunchedShell`].
///
/// Errors are returned verbatim to the caller — there is no silent
/// fallback path. If the binary was built without `--features tauri`,
/// or if the subprocess spawn refused, the caller gets a `String` error
/// it can surface in the TUI status feed.
#[cfg(feature = "tauri")]
pub fn open_dashboard(url: &str) -> Result<DashboardOutcome, String> {
    let slot = shell_slot();
    let mut guard = slot.lock().map_err(|e| e.to_string())?;

    if let Some(shell) = guard.as_mut() {
        if shell.is_alive() {
            return Ok(DashboardOutcome::ReusedShell);
        }
        *guard = None;
    }

    PenShell::launch(url)
        .map(|shell| {
            *guard = Some(shell);
            DashboardOutcome::LaunchedShell
        })
        .map_err(|e| {
            format!(
                "Tauri shell launch failed: {e}. \
                 Verify Microsoft Edge WebView2 Runtime is installed and rerun /pen-edit."
            )
        })
}

/// Compile-time guard for builds without `--features tauri`. The
/// `code-cli install` subcommand always passes `--features tauri`, so
/// reaching this branch means a custom local build that omitted the
/// feature flag. Callers see a clear error instead of a silent browser
/// fallback that no longer exists.
#[cfg(not(feature = "tauri"))]
pub fn open_dashboard(_url: &str) -> Result<DashboardOutcome, String> {
    Err("code-cli binary built without --features tauri. \
         Reinstall via `code-cli install` (the install subcommand now \
         always enables Tauri) or rebuild with `cargo build --release \
         --features tauri`."
        .to_string())
}

/// Kill the spawned Tauri webview subprocess, if any. Idempotent.
///
/// The code-cli binary calls this once `run_main` returns so the webview
/// closes alongside the TUI on normal exits. Abnormal exits (Ctrl+C
/// before TUI cleanup, SIGKILL) are not covered — at worst the user sees
/// an orphan webview window for a few seconds until the OS reaps it.
pub fn shutdown_dashboard() {
    #[cfg(feature = "tauri")]
    {
        if let Ok(mut guard) = shell_slot().lock()
            && let Some(shell) = guard.take()
        {
            shell.close();
        }
    }
}
