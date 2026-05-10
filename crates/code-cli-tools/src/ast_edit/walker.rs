//! File walking, language-extension filtering, and skip-directory rules
//! used to assemble the snapshot of files an AstEdit run will touch.
//!
//! `snapshot_paths` is the entry point: it expands each input path (file or
//! directory) into a deduplicated list of files whose extension matches the
//! requested language, while skipping common dependency / build / cache
//! directories so refactors do not accidentally rewrite vendored code.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use walkdir::{DirEntry, WalkDir};

pub(super) async fn read_snapshot(paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut snapshot = Vec::new();
    for path in paths {
        if let Ok(before) = tokio::fs::read_to_string(path).await {
            snapshot.push((path.clone(), before));
        }
    }
    snapshot
}

pub(super) fn snapshot_paths(paths: &[PathBuf], language: &str) -> Vec<PathBuf> {
    let extensions = language_extensions(language);
    let mut seen = BTreeSet::new();
    for path in paths {
        if path.is_file() {
            insert_snapshot_file(&mut seen, path, extensions);
        } else if path.is_dir() {
            insert_snapshot_dir(&mut seen, path, extensions);
        }
    }
    seen.into_iter().collect()
}

fn insert_snapshot_dir(seen: &mut BTreeSet<PathBuf>, root: &Path, extensions: &[&str]) {
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|entry| !is_skipped_dir(entry))
        .filter_map(Result::ok)
    {
        let path = entry.path();
        if path.is_file() {
            insert_snapshot_file(seen, path, extensions);
        }
    }
}

fn insert_snapshot_file(seen: &mut BTreeSet<PathBuf>, path: &Path, extensions: &[&str]) {
    if should_snapshot_file(path, extensions) {
        seen.insert(path.to_path_buf());
    }
}

fn should_snapshot_file(path: &Path, extensions: &[&str]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    extensions.contains(&ext.as_str())
}

fn language_extensions(language: &str) -> &'static [&'static str] {
    match language.to_ascii_lowercase().as_str() {
        "rust" | "rs" => &["rs"],
        "ts" | "typescript" => &["ts"],
        "tsx" => &["tsx"],
        "js" | "javascript" => &["js"],
        "jsx" => &["jsx"],
        "py" | "python" => &["py"],
        "go" | "golang" => &["go"],
        "java" => &["java"],
        _ => &[],
    }
}

fn is_skipped_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    matches!(
        entry.file_name().to_str(),
        Some(
            ".git"
                | ".code-cli"
                | "node_modules"
                | "target"
                | ".venv"
                | "venv"
                | "__pycache__"
                | ".mypy_cache"
                | ".pytest_cache"
                | "build"
                | "dist"
                | ".next"
                | "coverage"
        )
    )
}
