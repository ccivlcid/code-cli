//! Step 1-2 spike harness: open the Tauri webview without involving the TUI.
//!
//! Run with `cargo run -p code-cli-pen-shell --bin code-cli-pen-shell-test`.
//! For Step 2, start `code-cli-pen-server` on 9515 first; the spike points the
//! webview at the bundled PWA via `tauri.conf.json` for now.

fn main() -> anyhow::Result<()> {
    code_cli_pen_shell::run("http://127.0.0.1:9515")
}
