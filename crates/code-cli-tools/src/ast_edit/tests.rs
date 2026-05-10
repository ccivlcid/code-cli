use super::binary::AST_GREP_BIN_ENV;
use super::walker::snapshot_paths;
use super::{AstEditTool, truncate};
use crate::edit_journal;
use crate::permissions::ApprovalMode;
use crate::traits::{PermissionMode, Tool, ToolContext};
use serde_json::Value;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::OnceLock;
use tokio::sync::Mutex;

fn dummy_ctx() -> (ToolContext, std::path::PathBuf) {
    let cwd = std::env::temp_dir().join(format!("code-cli-ast-edit-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&cwd).unwrap();
    let ctx = ToolContext {
        cwd: cwd.clone(),
        session_id: "test".to_string(),
        permission_mode: PermissionMode::Bypass,
        session_allowed: vec![],
        disabled_tools: vec![],
        allowed_tools: None,
        read_files: vec![],
        turn_id: None,
        approval_mode: ApprovalMode::Off,
        progress: None,
        permission_tx: None,
        ask_user_tx: None,
    };
    (ctx, cwd)
}

fn ast_grep_env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn restore_ast_grep_env(previous: Option<OsString>) {
    unsafe {
        if let Some(value) = previous {
            std::env::set_var(AST_GREP_BIN_ENV, value);
        } else {
            std::env::remove_var(AST_GREP_BIN_ENV);
        }
    }
}

fn compile_fake_ast_grep() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::TempDir::new().unwrap();
    let source = dir.path().join("fake_ast_grep.rs");
    let binary = dir
        .path()
        .join(format!("fake_ast_grep{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&source, FAKE_AST_GREP_SOURCE).unwrap();

    let status = std::process::Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .status()
        .unwrap();
    assert!(status.success(), "failed to compile fake ast-grep");
    (dir, binary)
}

const FAKE_AST_GREP_SOURCE: &str = r#"
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("fake ast-grep 0.0.0");
        return;
    }
    if args.first().map(String::as_str) != Some("run") {
        eprintln!("expected run command");
        std::process::exit(2);
    }

    let mut update = false;
    let mut paths = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--lang" | "--pattern" | "--rewrite" => i += 2,
            "--update-all" => {
                update = true;
                i += 1;
            }
            flag if flag.starts_with("--") => i += 1,
            path => {
                paths.push(path.to_string());
                i += 1;
            }
        }
    }

    if !update {
        println!("preview only");
        return;
    }

    for path in paths {
        rewrite_file(Path::new(&path));
    }
}

fn rewrite_file(path: &Path) {
    if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
        return;
    }
    let Ok(before) = std::fs::read_to_string(path) else {
        return;
    };
    let after = before.replace("old_name()", "new_name()");
    if after != before {
        std::fs::write(path, after).unwrap();
        println!("rewrote {}", path.display());
    }
}
"#;

#[test]
fn name_is_ast_edit() {
    assert_eq!(AstEditTool.name(), "AstEdit");
}

#[test]
fn schema_lists_required_fields() {
    let schema = AstEditTool.input_schema();
    let required = schema
        .get("required")
        .and_then(Value::as_array)
        .expect("required array");
    let names: Vec<&str> = required.iter().filter_map(Value::as_str).collect();
    assert!(names.contains(&"language"));
    assert!(names.contains(&"pattern"));
    assert!(names.contains(&"rewrite"));
    assert!(names.contains(&"paths"));
}

#[test]
fn description_documents_dry_run_default() {
    let d = AstEditTool.description();
    assert!(d.contains("dry_run"));
    assert!(d.contains("Rerun with dry_run=false") || d.contains("rerunning with `dry_run=false`"));
}

#[tokio::test]
async fn missing_language_returns_error() {
    let (ctx, cwd) = dummy_ctx();
    let result = AstEditTool
        .call(
            serde_json::json!({
                "pattern": "$X",
                "rewrite": "$X",
                "paths": ["src"],
            }),
            &ctx,
        )
        .await;
    assert!(result.is_error());
    assert!(result.content().contains("language"));
    let _ = std::fs::remove_dir_all(cwd);
}

#[tokio::test]
async fn empty_paths_array_returns_error() {
    let (ctx, cwd) = dummy_ctx();
    let result = AstEditTool
        .call(
            serde_json::json!({
                "language": "rust",
                "pattern": "$X",
                "rewrite": "$X",
                "paths": [],
            }),
            &ctx,
        )
        .await;
    assert!(result.is_error());
    assert!(result.content().contains("paths"));
    let _ = std::fs::remove_dir_all(cwd);
}

#[tokio::test]
async fn path_outside_cwd_returns_error() {
    let (ctx, cwd) = dummy_ctx();
    let result = AstEditTool
        .call(
            serde_json::json!({
                "language": "rust",
                "pattern": "$X",
                "rewrite": "$X",
                "paths": ["../escape.rs"],
            }),
            &ctx,
        )
        .await;
    assert!(result.is_error());
    let msg = result.content();
    assert!(
        msg.contains("outside") || msg.contains("Access denied"),
        "expected path-escape rejection, got: {}",
        msg
    );
    let _ = std::fs::remove_dir_all(cwd);
}

#[tokio::test]
async fn apply_with_fake_ast_grep_rewrites_files_and_journals_changes() {
    let _guard = ast_grep_env_lock().lock().await;
    let previous = std::env::var_os(AST_GREP_BIN_ENV);
    let (_fake_dir, fake_bin) = compile_fake_ast_grep();
    unsafe {
        std::env::set_var(AST_GREP_BIN_ENV, &fake_bin);
    }

    let (ctx, cwd) = dummy_ctx();
    std::fs::create_dir_all(cwd.join("src")).unwrap();
    std::fs::create_dir_all(cwd.join("target")).unwrap();
    std::fs::write(cwd.join("src/a.rs"), "fn a() { old_name(); }\n").unwrap();
    std::fs::write(cwd.join("src/b.rs"), "fn b() { old_name(); }\n").unwrap();
    std::fs::write(cwd.join("src/readme.txt"), "old_name()\n").unwrap();
    std::fs::write(cwd.join("target/generated.rs"), "fn g() { old_name(); }\n").unwrap();

    let result = AstEditTool
        .call(
            serde_json::json!({
                "language": "rust",
                "pattern": "old_name()",
                "rewrite": "new_name()",
                "paths": ["."],
                "dry_run": false,
            }),
            &ctx,
        )
        .await;

    restore_ast_grep_env(previous);

    assert!(!result.is_error(), "{}", result.content());
    assert!(result.content().contains("2 file(s) changed"));
    assert!(
        std::fs::read_to_string(cwd.join("src/a.rs"))
            .unwrap()
            .contains("new_name()")
    );
    assert!(
        std::fs::read_to_string(cwd.join("src/b.rs"))
            .unwrap()
            .contains("new_name()")
    );
    assert!(
        std::fs::read_to_string(cwd.join("src/readme.txt"))
            .unwrap()
            .contains("old_name()")
    );
    assert!(
        std::fs::read_to_string(cwd.join("target/generated.rs"))
            .unwrap()
            .contains("old_name()")
    );

    let entries = edit_journal::read_all(&cwd);
    let paths: Vec<String> = entries
        .iter()
        .map(|entry| entry.path.replace('\\', "/"))
        .collect();
    assert_eq!(paths, vec!["src/a.rs", "src/b.rs"]);
    assert!(entries.iter().all(|entry| {
        entry
            .before_content
            .as_deref()
            .is_some_and(|before| before.contains("old_name()"))
    }));
    assert!(
        entries
            .iter()
            .all(|entry| entry.after_content.contains("new_name()"))
    );

    let _ = std::fs::remove_dir_all(cwd);
}

fn snapshot_rel_paths(root: &std::path::Path, paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

#[test]
fn snapshot_paths_for_directory_include_language_files_and_skip_generated_dirs() {
    let root = std::env::temp_dir().join(format!("code-cli-ast-snapshot-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("src/readme.txt"), "not rust\n").unwrap();
    std::fs::write(root.join("target/generated.rs"), "fn generated() {}\n").unwrap();

    let paths = snapshot_paths(std::slice::from_ref(&root), "rust");
    let rel = snapshot_rel_paths(&root, paths);

    assert_eq!(rel, vec!["src/lib.rs"]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn snapshot_paths_dedupes_overlapping_file_and_directory() {
    let root = std::env::temp_dir().join(format!("code-cli-ast-dedupe-{}", uuid::Uuid::new_v4()));
    let file = root.join("src/lib.rs");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(&file, "fn main() {}\n").unwrap();

    let paths = snapshot_paths(&[root.clone(), file], "rust");
    let rel = snapshot_rel_paths(&root, paths);

    assert_eq!(rel, vec!["src/lib.rs"]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn snapshot_paths_skip_common_dependency_and_generated_dirs() {
    let root =
        std::env::temp_dir().join(format!("code-cli-ast-skip-dirs-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("app")).unwrap();
    std::fs::create_dir_all(root.join(".venv/lib")).unwrap();
    std::fs::create_dir_all(root.join("__pycache__")).unwrap();
    std::fs::create_dir_all(root.join("build")).unwrap();
    std::fs::write(root.join("app/service.py"), "def old_name(): pass\n").unwrap();
    std::fs::write(root.join(".venv/lib/vendor.py"), "def old_name(): pass\n").unwrap();
    std::fs::write(
        root.join("__pycache__/generated.py"),
        "def old_name(): pass\n",
    )
    .unwrap();
    std::fs::write(root.join("build/generated.py"), "def old_name(): pass\n").unwrap();

    let paths = snapshot_paths(std::slice::from_ref(&root), "py");
    let rel = snapshot_rel_paths(&root, paths);

    assert_eq!(rel, vec!["app/service.py"]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn truncate_returns_input_unchanged_when_short() {
    assert_eq!(truncate("hi", 100), "hi");
}

#[test]
fn truncate_emits_marker_when_long() {
    let long = "a".repeat(200);
    let out = truncate(&long, 50);
    assert!(out.starts_with(&"a".repeat(50)));
    assert!(out.contains("truncated"));
    assert!(out.contains("200 bytes"));
}

#[test]
fn truncate_respects_utf8_boundaries() {
    // 3-byte UTF-8 char at boundary: ensure we don't slice mid-codepoint.
    let s = "한글한글한글";
    let out = truncate(s, 4);
    assert!(out.starts_with("한"));
}
