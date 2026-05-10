use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::UNIX_EPOCH;
use tokio::process::Command;

/// Git repository info for system prompt enrichment
#[derive(Debug, Default)]
pub struct GitInfo {
    pub is_git: bool,
    pub branch: Option<String>,
    pub default_branch: Option<String>,
    pub has_uncommitted: bool,
    pub recent_commits: Vec<String>,
    pub changed_files: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct WorktreeSnapshot {
    fingerprints: BTreeMap<String, u64>,
}

impl WorktreeSnapshot {
    pub fn changed_paths_since(&self, later: &Self) -> Vec<String> {
        let mut changed = later
            .fingerprints
            .iter()
            .filter(|(path, fingerprint)| self.fingerprints.get(*path) != Some(*fingerprint))
            .map(|(path, _)| path.clone())
            .collect::<Vec<_>>();
        for path in self.fingerprints.keys() {
            if !later.fingerprints.contains_key(path) {
                changed.push(path.clone());
            }
        }
        changed.sort();
        changed.dedup();
        changed
    }
}

/// Detect git info for the given directory
pub async fn detect_git_info(cwd: &Path) -> GitInfo {
    let mut info = GitInfo::default();

    let is_git = run_git(cwd, &["rev-parse", "--is-inside-work-tree"]).await;
    if is_git.as_deref() != Some("true") {
        return info;
    }
    info.is_git = true;

    info.branch = run_git(cwd, &["branch", "--show-current"]).await;

    info.default_branch = detect_default_branch(cwd).await;

    if let Some(status) = run_git(cwd, &["status", "--porcelain", "--no-renames"]).await {
        info.has_uncommitted = !status.is_empty();
        info.changed_files = status.lines().take(20).map(|l| l.to_string()).collect();
    }

    if let Some(log) = run_git(cwd, &["log", "--oneline", "-5", "--no-decorate"]).await {
        info.recent_commits = log.lines().map(|l| l.to_string()).collect();
    }

    info
}

/// Build a content-sensitive snapshot of dirty git paths.
///
/// The edit journal catches native Write/Edit tools. This snapshot is the
/// fallback for external CLI providers that modify files through their own
/// process and therefore bypass code-cli's journal.
pub async fn detect_worktree_snapshot(cwd: &Path) -> WorktreeSnapshot {
    let is_git = run_git(cwd, &["rev-parse", "--is-inside-work-tree"]).await;
    if is_git.as_deref() != Some("true") {
        return WorktreeSnapshot::default();
    }

    let Some(status) = run_git(cwd, &["status", "--porcelain", "--untracked-files=all"]).await
    else {
        return WorktreeSnapshot::default();
    };

    let mut fingerprints = BTreeMap::new();
    for line in status.lines().filter(|line| line.len() > 3) {
        let status_code = &line[..2];
        let path = parse_porcelain_path(line);
        if path.is_empty() {
            continue;
        }
        let fingerprint = if status_code == "??" {
            fingerprint_untracked(cwd, &path, line)
        } else {
            fingerprint_tracked(cwd, &path, line)
        };
        fingerprints.insert(path, fingerprint);
    }

    WorktreeSnapshot { fingerprints }
}

fn parse_porcelain_path(line: &str) -> String {
    let path = line.get(3..).unwrap_or_default();
    let path = path.rsplit(" -> ").next().unwrap_or(path);
    path.trim().trim_matches('"').to_string()
}

fn fingerprint_tracked(cwd: &Path, path: &str, status_line: &str) -> u64 {
    fingerprint_path_metadata(cwd, path, status_line)
}

fn fingerprint_untracked(cwd: &Path, path: &str, status_line: &str) -> u64 {
    fingerprint_path_metadata(cwd, path, status_line)
}

fn fingerprint_path_metadata(cwd: &Path, path: &str, status_line: &str) -> u64 {
    let full_path = cwd.join(path);
    let metadata = std::fs::metadata(full_path).ok();
    let len = metadata.as_ref().map(std::fs::Metadata::len).unwrap_or(0);
    let modified = metadata
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let extra = format!("{len}:{modified}");
    hash_parts([status_line.as_bytes(), extra.as_bytes()])
}

fn hash_parts<const N: usize>(parts: [&[u8]; N]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish()
}

async fn detect_default_branch(cwd: &Path) -> Option<String> {
    if let Some(remote) = run_git(
        cwd,
        &["symbolic-ref", "refs/remotes/origin/HEAD", "--short"],
    )
    .await
    {
        return remote
            .strip_prefix("origin/")
            .map(|s| s.to_string())
            .or(Some(remote));
    }
    for branch in &["main", "master"] {
        if run_git(cwd, &["rev-parse", "--verify", branch])
            .await
            .is_some()
        {
            return Some(branch.to_string());
        }
    }
    None
}

/// Run a git command and return trimmed stdout, or None on failure
async fn run_git(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = run_git_output(cwd, args).await?;

    let stdout = String::from_utf8_lossy(&output).trim().to_string();
    if stdout.is_empty() {
        return None;
    }
    Some(stdout)
}

async fn run_git_output(cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }
    Some(output.stdout)
}

/// Format git info for inclusion in system prompt
pub fn format_git_context(info: &GitInfo) -> String {
    if !info.is_git {
        return String::new();
    }

    let mut ctx = String::from("\nGit repository detected.\n");

    if let Some(branch) = &info.branch {
        ctx.push_str(&format!("Current branch: {}\n", branch));
    }
    if let Some(default) = &info.default_branch {
        ctx.push_str(&format!("Default branch: {}\n", default));
    }

    if info.has_uncommitted {
        ctx.push_str(&format!(
            "Uncommitted changes ({} files):\n",
            info.changed_files.len()
        ));
        for f in &info.changed_files {
            ctx.push_str(&format!("  {}\n", f));
        }
    } else {
        ctx.push_str("Working tree is clean.\n");
    }

    if !info.recent_commits.is_empty() {
        ctx.push_str("\nRecent commits:\n");
        for c in &info.recent_commits {
            ctx.push_str(&format!("  {}\n", c));
        }
    }

    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_snapshot_reports_changed_and_cleaned_paths() {
        let before = WorktreeSnapshot {
            fingerprints: BTreeMap::from([
                ("changed.txt".to_string(), 1),
                ("cleaned.txt".to_string(), 2),
                ("same.txt".to_string(), 3),
            ]),
        };
        let after = WorktreeSnapshot {
            fingerprints: BTreeMap::from([
                ("changed.txt".to_string(), 9),
                ("same.txt".to_string(), 3),
            ]),
        };

        assert_eq!(
            before.changed_paths_since(&after),
            vec!["changed.txt".to_string(), "cleaned.txt".to_string()]
        );
    }
}
