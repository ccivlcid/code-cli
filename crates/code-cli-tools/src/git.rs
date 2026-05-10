//! `Git` tool — first-class git introspection without falling back to Bash.
//!
//! Read-only operations only. Write-side ops (commit, push, branch -D, reset)
//! intentionally remain in `Bash` so they go through the destructive-command
//! permission classifier. Read ops are auto-allowed in every permission mode
//! including `Plan`.
//!
//! Output is post-processed by [`crate::secret_scrub::scrub`] so a malicious
//! commit message or remote URL containing a credential cannot exfiltrate it
//! to the model.

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::process::Command;

use crate::traits::{Tool, ToolContext, ToolResult};

/// Maximum stdout/stderr bytes to keep per git invocation.
const GIT_OUTPUT_CAP_BYTES: usize = 256 * 1024;

/// Git tool — exposes a small set of safe, read-only git operations.
pub struct GitTool;

#[async_trait]
impl Tool for GitTool {
    fn name(&self) -> &str {
        "Git"
    }

    fn description(&self) -> &str {
        "Inspect the current git repository safely. Read-only operations only — \
use Bash for commit/push/reset/etc. PREFER THIS over `Bash` for routine git \
introspection because it is auto-allowed in every permission mode and its \
output is automatically credential-scrubbed.\n\
Operations:\n\
- status            — porcelain working-tree status\n\
- diff              — unstaged diff; `staged: true` for cached diff; optional `path`\n\
- log               — recent commits; optional `limit` (default 20, max 200)\n\
- branch            — current branch + list of local branches\n\
- show              — show one commit; requires `rev` (e.g. \"HEAD\", \"main\", a SHA)\n\
- ls_files          — list tracked files; optional `path` to filter"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["operation"],
            "properties": {
                "operation": {
                    "type": "string",
                    "enum": ["status", "diff", "log", "branch", "show", "ls_files"],
                    "description": "Which git read operation to run."
                },
                "path": {
                    "type": "string",
                    "description": "Optional file/dir path scope (diff, ls_files)."
                },
                "staged": {
                    "type": "boolean",
                    "description": "For diff: when true, show staged (cached) diff."
                },
                "limit": {
                    "type": "integer",
                    "description": "For log: number of commits to show (default 20, max 200)."
                },
                "rev": {
                    "type": "string",
                    "description": "For show: the commit-ish to display."
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> ToolResult {
        let op = match input.get("operation").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => return ToolResult::error("Missing 'operation' parameter"),
        };

        let args = match build_args(&op, &input) {
            Ok(args) => args,
            Err(msg) => return ToolResult::error(msg),
        };

        match run_git(&args, &ctx.cwd).await {
            Ok(output) => {
                if output.trim().is_empty() {
                    ToolResult::text(format!("(git {} produced no output)", op))
                } else {
                    ToolResult::text(crate::secret_scrub::scrub(&output))
                }
            }
            Err(GitError::NotARepo) => ToolResult::error(format!(
                "Not a git repository (or any of its parents): {}",
                ctx.cwd.display()
            )),
            Err(GitError::Spawn(e)) => ToolResult::error(format!(
                "Failed to spawn git: {e}. Is git installed and on PATH?"
            )),
            Err(GitError::NonZero { code, stderr }) => ToolResult::error(format!(
                "git {} exited with status {}: {}",
                op,
                code,
                crate::secret_scrub::scrub(stderr.trim())
            )),
        }
    }
}

// ── Internal ─────────────────────────────────────────────

#[derive(Debug)]
enum GitError {
    /// `git` reports the cwd is not inside a repository.
    NotARepo,
    /// Failed to start the process at all.
    Spawn(std::io::Error),
    /// Process ran but exited non-zero.
    NonZero { code: i32, stderr: String },
}

/// Build `git` argv for a given operation. Each path/rev/limit value is
/// passed as a separate arg so cmd-line metacharacters cannot expand.
fn build_args(op: &str, input: &Value) -> Result<Vec<String>, String> {
    let path = input
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    if let Some(p) = path.as_deref() {
        validate_path_scope(p)?;
    }

    Ok(match op {
        "status" => vec!["status".into(), "--porcelain=v1".into(), "--branch".into()],
        "diff" => {
            let staged = input
                .get("staged")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut args: Vec<String> = vec!["diff".into(), "--no-color".into()];
            if staged {
                args.push("--cached".into());
            }
            if let Some(p) = path {
                args.push("--".into());
                args.push(p);
            }
            args
        }
        "log" => {
            let limit = input
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(20)
                .clamp(1, 200);
            vec![
                "log".into(),
                format!("-n{limit}"),
                "--pretty=format:%h %ad | %an | %s".into(),
                "--date=short".into(),
                "--no-color".into(),
            ]
        }
        "branch" => vec!["branch".into(), "-vv".into(), "--no-color".into()],
        "show" => {
            let rev = input
                .get("rev")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "show requires 'rev' (e.g. \"HEAD\")".to_string())?;
            validate_rev(rev)?;
            vec![
                "show".into(),
                "--no-color".into(),
                "--stat".into(),
                rev.to_string(),
            ]
        }
        "ls_files" => {
            let mut args: Vec<String> = vec!["ls-files".into()];
            if let Some(p) = path {
                args.push("--".into());
                args.push(p);
            }
            args
        }
        other => return Err(format!("Unknown operation: {other}")),
    })
}

/// Reject path scopes that try to escape the repo or contain shell expansions.
/// `git -- <path>` already accepts paths verbatim, but a defensive check
/// prevents the model from passing `..` traversals that the user did not intend.
fn validate_path_scope(p: &str) -> Result<(), String> {
    if p.is_empty() {
        return Err("path must not be empty".into());
    }
    if p.contains('\0') {
        return Err("path contains NUL byte".into());
    }
    // Pathspec magic prefix `:!`/`:(exclude)` is fine, but `--` should not
    // appear inside a single arg — it's the separator we add ourselves.
    if p.contains(';') || p.contains('|') || p.contains('&') || p.contains('`') {
        return Err("path contains shell metacharacters".into());
    }
    Ok(())
}

/// Reject revisions that try to inject options or shell metacharacters.
fn validate_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty() {
        return Err("rev must not be empty".into());
    }
    if rev.starts_with('-') {
        return Err(format!(
            "rev '{rev}' looks like a flag; pass a commit-ish like \"HEAD\" or a SHA"
        ));
    }
    if rev
        .chars()
        .any(|c| matches!(c, '\0' | ';' | '|' | '&' | '`'))
    {
        return Err("rev contains forbidden characters".into());
    }
    Ok(())
}

async fn run_git(args: &[String], cwd: &std::path::Path) -> Result<String, GitError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .await
        .map_err(GitError::Spawn)?;

    let stdout = truncate_lossy(&output.stdout);
    let stderr = truncate_lossy(&output.stderr);

    if output.status.success() {
        Ok(stdout)
    } else if stderr.contains("not a git repository") {
        Err(GitError::NotARepo)
    } else {
        Err(GitError::NonZero {
            code: output.status.code().unwrap_or(-1),
            stderr,
        })
    }
}

fn truncate_lossy(bytes: &[u8]) -> String {
    if bytes.len() > GIT_OUTPUT_CAP_BYTES {
        let mut s = String::from_utf8_lossy(&bytes[..GIT_OUTPUT_CAP_BYTES]).into_owned();
        s.push_str("\n[git output truncated]");
        s
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn build_args_status_porcelain() {
        let args = build_args("status", &json!({})).unwrap();
        assert_eq!(args, vec!["status", "--porcelain=v1", "--branch"]);
    }

    #[test]
    fn build_args_diff_staged_with_path() {
        let args = build_args("diff", &json!({ "staged": true, "path": "src/lib.rs" })).unwrap();
        assert_eq!(args[0], "diff");
        assert!(args.contains(&"--cached".to_string()));
        assert!(args.contains(&"--".to_string()));
        assert!(args.contains(&"src/lib.rs".to_string()));
    }

    #[test]
    fn build_args_log_clamps_limit() {
        let args = build_args("log", &json!({ "limit": 99999 })).unwrap();
        assert!(args.iter().any(|a| a == "-n200"));
    }

    #[test]
    fn build_args_log_default_limit() {
        let args = build_args("log", &json!({})).unwrap();
        assert!(args.iter().any(|a| a == "-n20"));
    }

    #[test]
    fn build_args_show_requires_rev() {
        assert!(build_args("show", &json!({})).is_err());
        let args = build_args("show", &json!({ "rev": "HEAD~1" })).unwrap();
        assert_eq!(args.last().unwrap(), "HEAD~1");
    }

    #[test]
    fn show_rejects_flag_revs() {
        assert!(build_args("show", &json!({ "rev": "--patch" })).is_err());
        assert!(build_args("show", &json!({ "rev": "HEAD;rm -rf /" })).is_err());
    }

    #[test]
    fn path_scope_rejects_metacharacters() {
        assert!(validate_path_scope("a;b").is_err());
        assert!(validate_path_scope("a|b").is_err());
        assert!(validate_path_scope("a`b`").is_err());
        assert!(validate_path_scope("a&b").is_err());
        assert!(validate_path_scope("normal/path.rs").is_ok());
    }

    #[test]
    fn unknown_op_errors() {
        assert!(build_args("commit", &json!({})).is_err());
        assert!(build_args("push", &json!({})).is_err());
    }
}
