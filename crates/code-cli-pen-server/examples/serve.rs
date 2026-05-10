//! Standalone pen-server harness for the Phase B Tauri spike.
//!
//! Binds the server on `127.0.0.1:9515` (the URL `code-cli-pen-shell`'s spike
//! binary is hard-coded against) and blocks until Ctrl+C. See
//! `docs/PEN_TAURI_PLAN.md` §7 Step 2 / `crates/code-cli-pen-shell/README.md`.
//!
//! ```powershell
//! # Terminal A
//! cargo run -p code-cli-pen-server --example serve
//!
//! # Terminal B
//! cargo run -p code-cli-pen-shell --bin code-cli-pen-shell-test
//! ```

use anyhow::Result;
use code_cli_pen_server::{PenServerConfig, serve};

#[tokio::main]
async fn main() -> Result<()> {
    let handle = serve(PenServerConfig::default()).await?;
    println!("pen-server listening at {} (Ctrl+C to stop)", handle.url());
    tokio::signal::ctrl_c().await?;
    handle.shutdown().await?;
    Ok(())
}
