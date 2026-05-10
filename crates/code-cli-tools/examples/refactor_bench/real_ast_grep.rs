use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use code_cli_tools::ast_edit::AstEditTool;
use code_cli_tools::permissions::ApprovalMode;
use code_cli_tools::traits::{PermissionMode, Tool, ToolContext};

use crate::fixture::RealAstGrepSmoke;
use crate::support::BenchResult;

const AST_GREP_BIN_ENV: &str = "CODE_CLI_AST_GREP_BIN";
const REAL_AST_GREP_BIN_ENV: &str = "CODE_CLI_REAL_AST_GREP_BIN";

pub async fn run() -> BenchResult<RealAstGrepSmoke> {
    let started = Instant::now();
    let Some(binary) = detect_binary() else {
        return Ok(skipped(started));
    };

    let workdir = create_workdir()?;
    write_fixture(&workdir)?;
    let previous_env = env::var_os(AST_GREP_BIN_ENV);
    set_ast_grep_env(&binary);

    let output = AstEditTool.call(input(), &tool_context(&workdir)).await;

    restore_ast_grep_env(previous_env);
    let smoke = evaluate_result(started, &binary, &workdir, &output);
    let _ = fs::remove_dir_all(&workdir);
    Ok(smoke)
}

fn detect_binary() -> Option<PathBuf> {
    if let Some(path) = env::var_os(REAL_AST_GREP_BIN_ENV).map(PathBuf::from) {
        return binary_responds(&path).then_some(path);
    }
    [PathBuf::from("ast-grep"), PathBuf::from("sg")]
        .into_iter()
        .find(|candidate| binary_responds(candidate))
}

fn binary_responds(path: &Path) -> bool {
    Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or_default()
}

fn create_workdir() -> BenchResult<PathBuf> {
    let workdir = env::temp_dir().join(format!("code-cli-real-ast-grep-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(workdir.join("src"))?;
    Ok(workdir)
}

fn write_fixture(workdir: &Path) -> BenchResult<()> {
    fs::write(
        workdir.join("src/main.rs"),
        "fn main() {\n    old_name();\n}\n\nfn old_name() {}\n",
    )?;
    fs::write(
        workdir.join("README.md"),
        "old_name() appears in docs and must not be rewritten.\n",
    )?;
    Ok(())
}

fn input() -> serde_json::Value {
    serde_json::json!({
        "language": "rust",
        "pattern": "old_name()",
        "rewrite": "new_name()",
        "paths": ["src", "README.md"],
        "dry_run": false,
    })
}

fn tool_context(workdir: &Path) -> ToolContext {
    ToolContext {
        cwd: workdir.to_path_buf(),
        session_id: "refactor-real-ast-grep-smoke".to_string(),
        permission_mode: PermissionMode::Bypass,
        session_allowed: vec![],
        disabled_tools: vec![],
        allowed_tools: None,
        read_files: vec![],
        turn_id: Some("refactor-real-ast-grep-smoke-turn".to_string()),
        approval_mode: ApprovalMode::Off,
        progress: None,
        permission_tx: None,
        ask_user_tx: None,
    }
}

fn evaluate_result(
    started: Instant,
    binary: &Path,
    workdir: &Path,
    output: &code_cli_tools::traits::ToolResult,
) -> RealAstGrepSmoke {
    let content = fs::read_to_string(workdir.join("src/main.rs")).unwrap_or_default();
    let docs = fs::read_to_string(workdir.join("README.md")).unwrap_or_default();
    let journal = code_cli_tools::edit_journal::read_all(workdir);
    let passed = !output.is_error()
        && content.contains("new_name();")
        && content.contains("fn old_name()")
        && docs.contains("old_name()")
        && journal.len() == 1;
    RealAstGrepSmoke {
        enabled: true,
        status: if passed { "passed" } else { "failed" }.to_string(),
        passed,
        binary: Some(binary.display().to_string()),
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        changed_files: if content.contains("new_name();") {
            vec!["src/main.rs".to_string()]
        } else {
            Vec::new()
        },
        journal_entries: journal.len(),
        message: output.content().to_string(),
    }
}

fn skipped(started: Instant) -> RealAstGrepSmoke {
    RealAstGrepSmoke {
        enabled: true,
        status: "skipped".to_string(),
        passed: true,
        binary: None,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
        changed_files: Vec::new(),
        journal_entries: 0,
        message: "real ast-grep smoke skipped: no ast-grep or sg binary found; set CODE_CLI_REAL_AST_GREP_BIN to force a binary".to_string(),
    }
}

fn set_ast_grep_env(path: &Path) {
    // SAFETY: the benchmark runs the smoke sequentially and restores the
    // process environment immediately after the AstEdit call.
    unsafe {
        env::set_var(AST_GREP_BIN_ENV, path);
    }
}

fn restore_ast_grep_env(previous: Option<OsString>) {
    // SAFETY: paired with `set_ast_grep_env`; no concurrent fixture task reads
    // this variable in the benchmark.
    unsafe {
        if let Some(value) = previous {
            env::set_var(AST_GREP_BIN_ENV, value);
        } else {
            env::remove_var(AST_GREP_BIN_ENV);
        }
    }
}
