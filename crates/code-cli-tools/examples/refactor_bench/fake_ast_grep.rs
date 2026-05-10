use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::support::BenchResult;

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
    let mut pattern = String::new();
    let mut rewrite = String::new();
    let mut paths = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--lang" => i += 2,
            "--pattern" => {
                pattern = args.get(i + 1).cloned().unwrap_or_default();
                i += 2;
            }
            "--rewrite" => {
                rewrite = args.get(i + 1).cloned().unwrap_or_default();
                i += 2;
            }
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
        println!("preview only: {} target(s)", paths.len());
        return;
    }
    if pattern.is_empty() {
        eprintln!("empty pattern");
        std::process::exit(2);
    }

    for path in paths {
        rewrite_file(Path::new(&path), &pattern, &rewrite);
    }
}

fn rewrite_file(path: &Path, pattern: &str, rewrite: &str) {
    let Ok(before) = std::fs::read_to_string(path) else {
        return;
    };
    let after = before.replace(pattern, rewrite);
    if after != before {
        std::fs::write(path, after).unwrap();
        println!("rewrote {}", path.display());
    }
}
"#;

pub struct FakeAstGrep {
    _dir: PathBuf,
    pub binary: PathBuf,
}

pub fn compile_fake_ast_grep() -> BenchResult<FakeAstGrep> {
    let dir = env::temp_dir().join(format!("code-cli-refactor-fake-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir)?;
    let source = dir.join("fake_ast_grep.rs");
    let binary = dir.join(format!("fake_ast_grep{}", env::consts::EXE_SUFFIX));
    fs::write(&source, FAKE_AST_GREP_SOURCE)?;
    let output = Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "failed to compile fake ast-grep: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(FakeAstGrep { _dir: dir, binary })
}
