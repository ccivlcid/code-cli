//! ast-grep binary discovery for [`AstEditTool`].
//!
//! code-cli does not bundle ast-grep — production users must install it
//! separately. The discovery order is:
//!   1. `CODE_CLI_AST_GREP_BIN` env override (used by tests to point at a fake).
//!   2. `ast-grep` on PATH.
//!   3. `sg` on PATH (the legacy short alias).
//!
//! Each candidate is probed via `--version`; only ones that exit successfully
//! qualify. Returning `None` lets the caller render a single, actionable
//! installation hint instead of failing inside the tool body.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;

pub(super) const AST_GREP_BIN_ENV: &str = "CODE_CLI_AST_GREP_BIN";

pub(super) async fn detect_binary() -> Option<PathBuf> {
    if let Some(configured) = configured_ast_grep_binary() {
        return binary_responds(&configured).await.then_some(configured);
    }

    for candidate in [PathBuf::from("ast-grep"), PathBuf::from("sg")] {
        if binary_responds(&candidate).await {
            return Some(candidate);
        }
    }
    None
}

fn configured_ast_grep_binary() -> Option<PathBuf> {
    std::env::var_os(AST_GREP_BIN_ENV).and_then(|value| {
        let path = PathBuf::from(value);
        (!path.as_os_str().is_empty()).then_some(path)
    })
}

async fn binary_responds(path: &Path) -> bool {
    let probe = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    matches!(probe, Ok(status) if status.success())
}
