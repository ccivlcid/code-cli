use crate::traits::{PermissionResult, Tool, ToolContext, ToolResult};
use async_trait::async_trait;

/// File edit tool based on string replacement.
pub struct FileEditTool;

#[async_trait]
impl Tool for FileEditTool {
    fn name(&self) -> &str {
        "Edit"
    }

    fn description(&self) -> &str {
        "Performs exact string replacements in files.\n\n\
         Usage:\n\
         - You must use your Read tool at least once before editing. This tool will error if you attempt an edit without reading the file.\n\
         - When editing text from Read tool output, ensure you preserve the exact indentation (tabs/spaces) as it appears. \
         Never include any part of the line number prefix in the old_string or new_string.\n\
         - ALWAYS prefer editing existing files in the codebase. NEVER write new files unless explicitly required.\n\
         - Only use emojis if the user explicitly requests it.\n\
         - The edit will FAIL if `old_string` is not unique in the file. Either provide a larger string with more surrounding context to make it unique or use `replace_all` to change every instance.\n\
         - Use `replace_all` for replacing and renaming strings across the file. This parameter is useful if you want to rename a variable for instance."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "The absolute path to the file to modify"
                },
                "old_string": {
                    "type": "string",
                    "description": "The text to replace"
                },
                "new_string": {
                    "type": "string",
                    "description": "The replacement text"
                },
                "replace_all": {
                    "type": "boolean",
                    "description": "Replace all occurrences (default false)"
                }
            },
            "required": ["file_path", "old_string", "new_string"]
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

        let old_string = match input.get("old_string").and_then(|v| v.as_str()) {
            Some(s) => s,
            None => return ToolResult::error("Missing 'old_string' parameter"),
        };

        let new_string = match input.get("new_string").and_then(|v| v.as_str()) {
            Some(s) => s,
            None => return ToolResult::error("Missing 'new_string' parameter"),
        };

        let replace_all = input
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if !ctx.has_read_file(&file_path) {
            return ToolResult::error(format!(
                "Refusing to edit {} because it has not been read in this session. Use Read first.",
                file_path.display()
            ));
        }

        // File size check: prevent OOM on huge files.
        const EDIT_SIZE_LIMIT: u64 = 1_048_576; // 1 MB
        match tokio::fs::metadata(&file_path).await {
            Ok(meta) => {
                let size = meta.len();
                if size > EDIT_SIZE_LIMIT {
                    return ToolResult::error(format!(
                        "File too large for editing ({} bytes).",
                        size
                    ));
                }
            }
            Err(e) => {
                return ToolResult::error(format!("Failed to stat {}: {}", file_path.display(), e));
            }
        }
        // Read the file before replacing content.
        let content = match tokio::fs::read_to_string(&file_path).await {
            Ok(c) => c,
            Err(e) => {
                return ToolResult::error(format!("Failed to read {}: {}", file_path.display(), e));
            }
        };
        // Validate the replacement target.
        let count = content.matches(old_string).count();
        if count == 0 {
            return ToolResult::error(format!("old_string not found in {}", file_path.display()));
        }

        if count > 1 && !replace_all {
            return ToolResult::error(format!(
                "old_string found {} times in {}. Use replace_all: true to replace all occurrences.",
                count,
                file_path.display()
            ));
        }
        // Apply the replacement.
        let new_content = if replace_all {
            content.replace(old_string, new_string)
        } else {
            content.replacen(old_string, new_string, 1)
        };

        match tokio::fs::write(&file_path, &new_content).await {
            Ok(()) => {
                // Record the pre-edit content so `/undo` can revert this edit.
                let rel = code_cli_index::path::to_canonical_rel_or_abs(&file_path, &ctx.cwd);
                let entry = crate::edit_journal::EditEntry::new(
                    "edit",
                    rel,
                    Some(content.clone()),
                    new_content.clone(),
                )
                .with_turn_id(ctx.turn_id.clone());
                crate::edit_journal::append(&ctx.cwd, &entry);

                let diff = format!(
                    "--- {path}\n+++ {path}\n@@ edit @@\n{removed}\n---\n{added}",
                    path = file_path.display(),
                    removed = old_string
                        .lines()
                        .map(|l| format!("- {}", l))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    added = new_string
                        .lines()
                        .map(|l| format!("+ {}", l))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                ToolResult::text(format!(
                    "Edit applied to {} ({} replacement{}):\n\n{}",
                    file_path.display(),
                    if replace_all { count } else { 1 },
                    if count > 1 && replace_all { "s" } else { "" },
                    diff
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
        // Path-safety is a hard wall and must run regardless of permission mode.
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
                reason: "File edits blocked in plan mode".to_string(),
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
        std::env::temp_dir().join(format!("code-cli-edit-{}", uuid::Uuid::new_v4()))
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
    async fn refuses_to_edit_file_that_was_not_read() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("existing.txt");
        std::fs::write(&file, "old").unwrap();
        let tool = FileEditTool;

        let result = tool
            .call(
                serde_json::json!({
                    "file_path": file,
                    "old_string": "old",
                    "new_string": "new"
                }),
                &ctx(dir.clone()),
            )
            .await;

        assert!(
            matches!(result.output, ToolOutput::Error(message) if message.contains("Use Read first"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
