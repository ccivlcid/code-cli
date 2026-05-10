//! Workspace crawler: walks `**/*.rs` and `.code-cli/wiki/**/*.md` files.
//!
//! Excludes `target/`, `.git/`, symlinks, and `.gitignore`-matched paths.
//! Maximum depth 16 for Rust files, 8 for wiki/policy files.

use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use walkdir::WalkDir;

/// A file discovered by the crawler with its kind.
#[derive(Debug, Clone)]
pub struct CrawledFile {
    /// Absolute path to the file.
    pub abs_path: PathBuf,
    /// Path relative to the workspace root.
    pub rel_path: String,
    /// What kind of file this is.
    pub kind: FileKind,
}

/// Distinguishes source-code files from policy/wiki markdown files.
///
/// The variant is named `Rust` for backwards compatibility, but the crawler
/// returns every supported source file under it — see [`SOURCE_EXTENSIONS`] for
/// the actual list (Rust, TypeScript/JavaScript, Python, Go, Java, JSP).
/// Per-language dispatch happens in [`crate::code_parser::parse_source_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// A source-code file in any language listed in [`SOURCE_EXTENSIONS`].
    Rust,
    /// A `.md` policy/wiki document.
    Policy,
}

/// Source-file extensions the index recognises as code.
///
/// Order doesn't matter; matching is case-insensitive against the file's
/// extension.
pub const SOURCE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "pyi", "go", "java", "jsp", "jspx",
];

/// Collect all crawlable files under `root`.
///
/// Returns `(rust_files, policy_files)` in deterministic order
/// (sorted by `rel_path`).
pub fn collect_files(root: &Path) -> (Vec<CrawledFile>, Vec<CrawledFile>) {
    let exclude = build_exclude_set();

    let mut rust_files = Vec::new();
    collect_rust(root, &exclude, &mut rust_files);
    rust_files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let mut policy_files = Vec::new();
    collect_policy(root, &mut policy_files);
    policy_files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    (rust_files, policy_files)
}

fn build_exclude_set() -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    // These component names are always excluded regardless of depth.
    let _ = builder.add(Glob::new("**/target/**").unwrap_or_else(|_| Glob::new("target").unwrap()));
    let _ = builder.add(Glob::new("**/.git/**").unwrap_or_else(|_| Glob::new(".git").unwrap()));
    builder
        .build()
        .unwrap_or_else(|_| GlobSetBuilder::new().build().unwrap())
}

fn is_excluded_component(path: &Path) -> bool {
    path.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        matches!(
            s.as_ref(),
            // Build/cache directories that hold third-party / generated code.
            "target"           // Rust
                | ".git"
                | "node_modules" // npm/yarn/pnpm
                | "dist"         // bundled output
                | "build"
                | "out"
                | ".next"
                | ".nuxt"
                | "__pycache__"  // Python bytecode
                | ".venv"
                | "venv"
                | "vendor"       // Go modules cache
                | ".idea"
                | ".vscode"
                | ".code-cli" // index/sessions/skills live under here
        )
    })
}

fn has_source_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|x| x.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SOURCE_EXTENSIONS.iter().any(|allowed| *allowed == lower)
}

fn collect_rust(root: &Path, _exclude: &GlobSet, out: &mut Vec<CrawledFile>) {
    for entry in WalkDir::new(root)
        .max_depth(16)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        if is_excluded_component(path) {
            continue;
        }
        if !has_source_extension(path) {
            continue;
        }
        let rel = rel_path_str(path, root);
        out.push(CrawledFile {
            abs_path: path.to_path_buf(),
            rel_path: rel,
            kind: FileKind::Rust,
        });
    }
}

fn collect_policy(root: &Path, out: &mut Vec<CrawledFile>) {
    // Two supported policy/wiki roots, in priority order:
    //   1. `<root>/.code-cli/wiki` — preferred location (project-scoped).
    //   2. `<root>/wiki`         — legacy fallback for repos that predate the
    //                              `.code-cli/` convention.
    // Only the first directory that exists is walked.
    let candidates = [root.join(".code-cli").join("wiki"), root.join("wiki")];

    for wiki_root in candidates.iter() {
        if !wiki_root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(wiki_root)
            .max_depth(8)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            if path.extension().and_then(|x| x.to_str()) != Some("md") {
                continue;
            }
            let rel = rel_path_str(path, root);
            out.push(CrawledFile {
                abs_path: path.to_path_buf(),
                rel_path: rel,
                kind: FileKind::Policy,
            });
        }
        // Only use the first candidate directory that exists.
        break;
    }
}

fn rel_path_str(path: &Path, root: &Path) -> String {
    crate::path::to_canonical_rel_or_abs(path, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn target_dir_excluded() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let target_rs = root.join("target").join("debug").join("build.rs");
        fs::create_dir_all(target_rs.parent().unwrap()).unwrap();
        fs::write(&target_rs, "fn main() {}").unwrap();
        let src_rs = root.join("src").join("lib.rs");
        fs::create_dir_all(src_rs.parent().unwrap()).unwrap();
        fs::write(&src_rs, "").unwrap();

        let (rust_files, _) = collect_files(root);
        assert!(rust_files.iter().all(|f| !f.rel_path.contains("target")));
        assert!(rust_files.iter().any(|f| f.rel_path.contains("lib.rs")));
    }

    #[test]
    fn policy_files_collected_from_code_cli_wiki() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let wiki = root.join(".code-cli").join("wiki");
        fs::create_dir_all(&wiki).unwrap();
        fs::write(
            wiki.join("auth-policy.md"),
            "---\ntype: policy_doc\ntags: [auth]\n---\nbody",
        )
        .unwrap();

        let (_, policy) = collect_files(root);
        assert_eq!(policy.len(), 1);
        assert_eq!(policy[0].kind, FileKind::Policy);
    }
}
