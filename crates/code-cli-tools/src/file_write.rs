use crate::traits::{PermissionResult, Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// Render a file path relative to `cwd` for journal storage. Falls back to
/// the absolute path if the file lives outside `cwd`. Forward-slashed in
/// both branches via [`code_cli_index::path::to_canonical_rel_or_abs`] so
/// downstream displays don't show mixed separators on Windows.
fn relative_to_cwd(path: &std::path::Path, cwd: &std::path::Path) -> String {
    code_cli_index::path::to_canonical_rel_or_abs(path, cwd)
}

/// File write tool.
pub struct FileWriteTool;

#[async_trait]
impl Tool for FileWriteTool {
    fn name(&self) -> &str {
        "Write"
    }

    fn description(&self) -> &str {
        "Writes a file to the local filesystem.\n\n\
         Usage:\n\
         - This tool will overwrite the existing file if there is one at the provided path.\n\
         - If this is an existing file, you MUST use the Read tool first to read the file's contents. This tool will fail if you did not read the file first.\n\
         - Prefer the Edit tool for modifying existing files; it only sends the diff. Only use this tool to create new files or for complete rewrites.\n\
         - NEVER create documentation files (*.md) or README files unless explicitly requested by the User.\n\
         - Only use emojis if the user explicitly requests it. Avoid writing emojis to files unless asked."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "The absolute path to the file to write"
                },
                "content": {
                    "type": "string",
                    "description": "The content to write"
                }
            },
            "required": ["file_path", "content"]
        })
    }

    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult {
        let file_path = match input.get("file_path").and_then(|v| v.as_str()) {
            Some(p) => {
                let path = std::path::Path::new(p);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    ctx.cwd.join(p)
                }
            }
            None => return ToolResult::error("Missing 'file_path' parameter"),
        };

        let file_path = match crate::traits::validate_file_path(&file_path, &ctx.cwd) {
            Ok(p) => p,
            Err(e) => return ToolResult::error(e),
        };

        let content = match input.get("content").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => return ToolResult::error("Missing 'content' parameter"),
        };

        if file_path.exists() && !ctx.has_read_file(&file_path) {
            return ToolResult::error(format!(
                "Refusing to overwrite {} because it has not been read in this session. Use Read first.",
                file_path.display()
            ));
        }

        // Capture pre-write content for the undo journal. None means the file
        // didn't exist (creation; undo will delete).
        let before_content: Option<String> = if file_path.exists() {
            tokio::fs::read_to_string(&file_path).await.ok()
        } else {
            None
        };
        // Create the parent directory if needed.
        if let Some(parent) = file_path.parent()
            && let Err(e) = tokio::fs::create_dir_all(parent).await
        {
            return ToolResult::error(format!("Failed to create directory: {}", e));
        }

        match tokio::fs::write(&file_path, content).await {
            Ok(()) => {
                let rel = relative_to_cwd(&file_path, &ctx.cwd);
                let entry = crate::edit_journal::EditEntry::new(
                    "write",
                    rel,
                    before_content,
                    content.to_string(),
                )
                .with_turn_id(ctx.turn_id.clone());
                crate::edit_journal::append(&ctx.cwd, &entry);
                ToolResult::text(format!(
                    "File written successfully at: {}",
                    file_path.display()
                ))
            }
            Err(e) => ToolResult::error(format!("Failed to write {}: {}", file_path.display(), e)),
        }
    }

    async fn check_permissions(
        &self,
        input: &serde_json::Value,
        ctx: &ToolContext,
    ) -> PermissionResult {
        // Path-safety is a hard wall: it must run regardless of permission mode
        // so Bypass cannot silently overwrite `.git/hooks/*`, `.code-cli/settings.json`,
        // `.bashrc`, etc.
        if let Some(path_str) = input.get("file_path").and_then(|v| v.as_str()) {
            let path = std::path::Path::new(path_str);
            if let Some(reason) = crate::permissions::check_path_safety(path, true) {
                return PermissionResult::Deny { reason };
            }
        }
        if ctx.permission_mode == crate::traits::PermissionMode::Bypass {
            return PermissionResult::Allow;
        }
        if ctx.permission_mode == crate::traits::PermissionMode::Plan {
            return PermissionResult::Deny {
                reason: "File writes blocked in plan mode".to_string(),
            };
        }
        PermissionResult::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{PermissionMode, ToolOutput};

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("code-cli-write-{}", uuid::Uuid::new_v4()))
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
    async fn refuses_to_overwrite_file_that_was_not_read() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("existing.txt");
        std::fs::write(&file, "old").unwrap();
        let tool = FileWriteTool;

        let result = tool
            .call(
                serde_json::json!({ "file_path": file, "content": "new" }),
                &ctx(dir.clone()),
            )
            .await;

        assert!(
            matches!(result.output, ToolOutput::Error(message) if message.contains("Use Read first"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
