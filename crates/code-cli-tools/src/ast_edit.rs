//! `AstEdit` — structural code editing via the external `ast-grep` CLI.
//!
//! Where `Edit` performs exact-string replacement, `AstEdit` understands the
//! source-language syntax tree: one `pattern → rewrite` rule rewrites every
//! structural match across the supplied paths regardless of whitespace,
//! comments, or argument count. Useful for signature changes propagated to
//! call sites, mass `unwrap()` removal, and other refactors where Edit's
//! literal-match contract is too brittle.
//!
//! Backed by the external `ast-grep` (or `sg`) binary — code-cli does **not**
//! ship ast-grep as a Cargo dependency. When neither binary is on PATH, the
//! tool returns an actionable installation hint instead of failing silently.
//!
//! `dry_run` defaults to `true`: the response previews matches and the model
//! is expected to confirm intent before rerunning with `dry_run = false`.
//! Applied changes are journalled per-file via `edit_journal::append` so
//! `/undo` and `/undo-turn` recover them.
//!
//! Submodules carve up the implementation:
//! - [`binary`] handles ast-grep binary discovery (env override + PATH probes).
//! - [`walker`] expands target paths into language-filtered file snapshots
//!   while skipping common dependency / build / cache directories.
//! - `tests` covers argument validation, path-escape rejection, snapshot
//!   filtering, and an end-to-end apply path against a fake ast-grep binary.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use serde_json::Value;
use tokio::process::Command;

use crate::edit_journal;
use crate::traits::{Tool, ToolContext, ToolResult, validate_file_path};

mod binary;
mod walker;

#[cfg(test)]
mod tests;

/// Maximum stdout characters surfaced back to the model in either preview or
/// apply mode. Ast-grep output for large refactors can be megabytes; the
/// turn-loop budget cannot afford that, so we truncate with a clear marker.
const MAX_STDOUT_PREVIEW: usize = 8_000;
const MAX_STDOUT_APPLY: usize = 4_000;

/// Structural code editing tool. See module docs.
pub struct AstEditTool;

impl AstEditTool {
    /// Stable tool name; mirrored in registration sites.
    pub const NAME: &'static str = "AstEdit";
}

#[async_trait]
impl Tool for AstEditTool {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn description(&self) -> &str {
        "Rewrite code by AST pattern instead of literal string match.\n\
         Backed by the external `ast-grep` (or `sg`) binary, which must be installed separately.\n\n\
         Use this for STRUCTURAL refactors where `Edit` is brittle:\n\
         - add/remove an argument to a function and propagate to all call sites,\n\
         - rename a method or field across many files,\n\
         - replace `.unwrap()` with `?` on every expression site,\n\
         - wrap or unwrap expressions (e.g. `Some($E)` -> `$E`).\n\n\
         Pattern syntax uses ast-grep meta-variables: `$X` matches one node, `$$$ARGS` matches a list.\n\
         `dry_run` defaults to `true`; the preview lists every match so the model can verify intent\n\
         before rerunning with `dry_run=false` to apply. Applied changes are recorded in the\n\
         edit-journal and revertable via `/undo` / `/undo-turn`.\n\n\
         Examples (each is a clear win over Edit):\n\
           Add a `cancel: CancellationToken` arg to every call of submit:\n\
             pattern='submit($$$ARGS)', rewrite='submit($$$ARGS, cancel)', language='rust'\n\
           Replace .unwrap() with `?`:\n\
             pattern='$E.unwrap()', rewrite='$E?', language='rust'\n\
           Rename a TS method:\n\
             pattern='$X.oldName($$$A)', rewrite='$X.newName($$$A)', language='ts'\n\n\
         Supported `language` values match ast-grep's `--lang` flag (rust, ts, tsx, js, jsx, py, go, java)."
    }

    fn input_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "language": {
                    "type": "string",
                    "description": "Source language code passed to ast-grep --lang (rust, ts, tsx, js, jsx, py, go, java)."
                },
                "pattern": {
                    "type": "string",
                    "description": "ast-grep pattern. Meta-variables: $X (single node), $$$ARGS (list)."
                },
                "rewrite": {
                    "type": "string",
                    "description": "Rewrite template using the same meta-variables as the pattern."
                },
                "paths": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Files or directories to scan (relative to cwd or absolute). All paths must be inside the working directory."
                },
                "dry_run": {
                    "type": "boolean",
                    "description": "When true (default), preview matches without writing. Set to false to apply.",
                    "default": true
                }
            },
            "required": ["language", "pattern", "rewrite", "paths"]
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> ToolResult {
        let language = match input.get("language").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => return ToolResult::error("Missing or empty 'language' parameter"),
        };
        let pattern = match input.get("pattern").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => return ToolResult::error("Missing or empty 'pattern' parameter"),
        };
        let rewrite = match input.get("rewrite").and_then(Value::as_str) {
            Some(s) => s.to_string(),
            None => return ToolResult::error("Missing 'rewrite' parameter"),
        };
        let paths_raw: Vec<String> = match input.get("paths").and_then(Value::as_array) {
            Some(a) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            None => return ToolResult::error("Missing 'paths' parameter (array of strings)"),
        };
        if paths_raw.is_empty() {
            return ToolResult::error("'paths' must not be empty");
        }
        let dry_run = input
            .get("dry_run")
            .and_then(Value::as_bool)
            .unwrap_or(true);

        let mut resolved_paths: Vec<PathBuf> = Vec::with_capacity(paths_raw.len());
        for raw in &paths_raw {
            let p = std::path::Path::new(raw);
            let absolute = if p.is_absolute() {
                p.to_path_buf()
            } else {
                ctx.cwd.join(p)
            };
            match validate_file_path(&absolute, &ctx.cwd) {
                Ok(canon) => resolved_paths.push(canon),
                Err(e) => return ToolResult::error(format!("path '{}': {}", raw, e)),
            }
        }

        let bin = match binary::detect_binary().await {
            Some(b) => b,
            None => {
                return ToolResult::error(
                    "ast-grep binary not found on PATH. Install with `cargo install ast-grep --locked` \
                     or follow https://ast-grep.github.io/guide/quick-start.html, then rerun.",
                );
            }
        };

        let command_paths = walker::snapshot_paths(&resolved_paths, &language);
        if command_paths.is_empty() {
            return ToolResult::text(format!(
                "AstEdit found no eligible files for language={} across {} target path(s).",
                language,
                resolved_paths.len()
            ));
        }
        let pre_content = if dry_run {
            Vec::new()
        } else {
            walker::read_snapshot(&command_paths).await
        };

        let mut cmd = Command::new(bin);
        cmd.arg("run")
            .arg("--lang")
            .arg(&language)
            .arg("--pattern")
            .arg(&pattern)
            .arg("--rewrite")
            .arg(&rewrite);
        if !dry_run {
            cmd.arg("--update-all");
        }
        for path in &command_paths {
            cmd.arg(path);
        }
        cmd.current_dir(&ctx.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let output = match cmd.output().await {
            Ok(o) => o,
            Err(e) => return ToolResult::error(format!("ast-grep launch failed: {}", e)),
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return ToolResult::error(format!(
                "ast-grep exited {}{}",
                output.status,
                if stderr.is_empty() {
                    String::new()
                } else {
                    format!(": {}", stderr)
                }
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();

        if dry_run {
            let preview = if stdout.trim().is_empty() {
                "No matches.".to_string()
            } else {
                truncate(&stdout, MAX_STDOUT_PREVIEW)
            };
            return ToolResult::text(format!(
                "AstEdit dry_run preview ({} target path(s), language={}):\n{}\n\
                 \nRerun with dry_run=false to apply.",
                command_paths.len(),
                language,
                preview
            ));
        }

        let mut changed_paths: Vec<String> = Vec::new();
        for (path, before) in &pre_content {
            let after = match tokio::fs::read_to_string(path).await {
                Ok(s) => s,
                Err(_) => continue,
            };
            if before == &after {
                continue;
            }
            let rel = relative_path(path, &ctx.cwd);
            let entry = edit_journal::EditEntry::new("ast_edit", &rel, Some(before.clone()), after)
                .with_turn_id(ctx.turn_id.clone());
            edit_journal::append(&ctx.cwd, &entry);
            changed_paths.push(rel);
        }

        ToolResult::text(format!(
            "AstEdit applied: {} file(s) changed across {} target path(s).{}\n{}",
            changed_paths.len(),
            command_paths.len(),
            if changed_paths.is_empty() {
                String::new()
            } else {
                format!("\nChanged: {}", changed_paths.join(", "))
            },
            truncate(stdout.trim(), MAX_STDOUT_APPLY)
        ))
    }
}

/// Truncate `s` to at most `max` bytes on a UTF-8 boundary, with a marker.
fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}...\n[truncated, {} bytes total]", &s[..end], s.len())
}

fn relative_path(path: &Path, cwd: &Path) -> String {
    let cwd_canonical = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    path.strip_prefix(&cwd_canonical)
        .or_else(|_| path.strip_prefix(cwd))
        .unwrap_or(path)
        .to_string_lossy()
        .to_string()
}
