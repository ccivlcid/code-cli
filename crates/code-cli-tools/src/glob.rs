use crate::traits::{Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// Glob file pattern matching tool.
pub struct GlobTool;

#[async_trait]
impl Tool for GlobTool {
    fn name(&self) -> &str {
        "Glob"
    }

    fn description(&self) -> &str {
        "Fast file pattern matching tool that works with any codebase size.\n\n\
         - Supports glob patterns like \"**/*.js\" or \"src/**/*.ts\"\n\
         - Returns matching file paths sorted by modification time\n\
         - Use this tool when you need to find files by name patterns\n\
         - When you are doing an open-ended search that may require multiple rounds of globbing and grepping, use the Agent tool instead"
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern (e.g. '**/*.rs', 'src/**/*.ts')"
                },
                "path": {
                    "type": "string",
                    "description": "Base directory to search in"
                }
            },
            "required": ["pattern"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let pattern = match input.get("pattern").and_then(|v| v.as_str()) {
            Some(p) => p,
            None => return ToolResult::error("Missing 'pattern' parameter"),
        };

        let base_path = input
            .get("path")
            .and_then(|v| v.as_str())
            .map(|p| {
                let path = std::path::Path::new(p);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    ctx.cwd.join(p)
                }
            })
            .unwrap_or_else(|| ctx.cwd.clone());
        let base_path = match crate::traits::validate_file_path(&base_path, &ctx.cwd) {
            Ok(path) => path,
            Err(e) => return ToolResult::error(e),
        };

        let glob_matcher = match globset::GlobBuilder::new(pattern)
            .literal_separator(false)
            .build()
        {
            Ok(g) => g.compile_matcher(),
            Err(e) => return ToolResult::error(format!("Invalid glob pattern: {}", e)),
        };

        let start_time = std::time::Instant::now();

        let (matches, total_found) = tokio::task::spawn_blocking(move || {
            let mut all_matches = Vec::new();
            let walker = walkdir::WalkDir::new(&base_path)
                .follow_links(false)
                .max_depth(20)
                .into_iter()
                .filter_entry(|entry| entry.depth() == 0 || !is_hidden_or_ignored(entry));

            for entry in walker.filter_map(|e| e.ok()) {
                if entry.file_type().is_file() {
                    let rel_path = entry
                        .path()
                        .strip_prefix(&base_path)
                        .unwrap_or(entry.path());
                    if glob_matcher.is_match(rel_path) {
                        let mtime = entry
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                        all_matches.push((entry.path().to_path_buf(), mtime));
                    }
                }
            }
            let total = all_matches.len();
            all_matches.sort_by(|a, b| b.1.cmp(&a.1));
            all_matches.truncate(100);
            let paths: Vec<String> = all_matches
                .into_iter()
                .map(|(path, _)| path.to_string_lossy().to_string())
                .collect();
            (paths, total)
        })
        .await
        .unwrap_or_default();

        let duration_ms = start_time.elapsed().as_millis();

        if matches.is_empty() {
            ToolResult::text(format!(
                "No files matched the pattern.\n[0 files found in {}ms]",
                duration_ms
            ))
        } else {
            let truncated_msg = if total_found > 100 {
                ", truncated to 100"
            } else {
                ""
            };
            let footer = format!(
                "\n[{} files found in {}ms{}]",
                total_found, duration_ms, truncated_msg
            );
            ToolResult::text(format!("{}{}", matches.join("\n"), footer))
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
    fn is_read_only(&self) -> bool {
        true
    }
}

fn is_hidden_or_ignored(entry: &walkdir::DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy();

    if name.starts_with('.') && name != "." {
        return true;
    }

    matches!(
        name.as_ref(),
        "node_modules"
            | "target"
            | "dist"
            | "build"
            | "__pycache__"
            | "vendor"
            | ".git"
            | ".hg"
            | ".svn"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::PermissionMode;

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("code-cli-glob-{}", uuid::Uuid::new_v4()))
    }

    fn ctx(cwd: std::path::PathBuf) -> ToolContext {
        ToolContext {
            cwd,
            session_id: "test".to_string(),
            permission_mode: PermissionMode::Bypass,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: crate::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        }
    }

    #[tokio::test]
    async fn skips_ignored_directories() {
        let dir = temp_dir();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("src").join("main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.join("target").join("generated.rs"), "generated").unwrap();
        let tool = GlobTool;

        let output = tool
            .call(
                serde_json::json!({ "pattern": "**/*.rs" }),
                &ctx(dir.clone()),
            )
            .await
            .content()
            .to_string();

        assert!(output.contains("main.rs"));
        assert!(!output.contains("generated.rs"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
