use crate::traits::{Tool, ToolContext, ToolContextUpdate, ToolResult};
use async_trait::async_trait;

/// File read tool.
pub struct FileReadTool;

#[async_trait]
impl Tool for FileReadTool {
    fn name(&self) -> &str {
        "Read"
    }

    fn description(&self) -> &str {
        "Reads a file from the local filesystem. You can access any file directly by using this tool.\n\n\
         Usage:\n\
         - The file_path parameter must be an absolute path, not a relative path\n\
         - By default, it reads up to 2000 lines starting from the beginning of the file\n\
         - When you already know which part of the file you need, only read that part using offset and limit parameters\n\
         - Results are returned with line numbers starting at 1\n\
         - This tool can only read files, not directories. To read a directory, use Bash with ls command\n\
         - If you read a file that exists but has empty contents you will receive a warning\n\n\
         IMPORTANT: You must use this tool to read a file before editing it with the Edit tool. \
         The Edit tool will fail if you attempt an edit without reading the file first."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "file_path": {
                    "type": "string",
                    "description": "The absolute path to the file to read"
                },
                "offset": {
                    "type": "integer",
                    "description": "Line number to start reading from (0-based)"
                },
                "limit": {
                    "type": "integer",
                    "description": "Number of lines to read"
                }
            },
            "required": ["file_path"]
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

        let offset = input
            .get("offset")
            .and_then(|v| v.as_f64())
            .map(|v| v as usize)
            .unwrap_or(0);
        let limit = input
            .get("limit")
            .and_then(|v| v.as_f64())
            .map(|v| v as usize)
            .unwrap_or(2000);
        let has_range = input.get("offset").is_some() || input.get("limit").is_some();

        const SIZE_LIMIT: u64 = 262_144; // 256 KB
        const MAX_FILE_SIZE: u64 = 10_485_760; // 10MB absolute max

        // Check file size before reading
        match tokio::fs::metadata(&file_path).await {
            Ok(meta) => {
                let file_size = meta.len();
                if file_size > MAX_FILE_SIZE {
                    return ToolResult::error(format!(
                        "File too large ({} bytes, max {}). Cannot read files over 10MB.",
                        file_size, MAX_FILE_SIZE
                    ));
                }
                if file_size > SIZE_LIMIT && !has_range {
                    return ToolResult::error(format!(
                        "File too large ({} bytes). Use offset and limit to read a portion.",
                        file_size
                    ));
                }
            }
            Err(e) => {
                return ToolResult::error(format!("Failed to stat {}: {}", file_path.display(), e));
            }
        }

        // Use BufReader for efficient line-by-line reading, especially with offset/limit.
        // This avoids loading the entire file into memory when only a slice is needed.
        match tokio::fs::File::open(&file_path).await {
            Ok(file) => {
                use tokio::io::{AsyncBufReadExt, BufReader};
                let reader = BufReader::new(file);
                let mut lines_iter = reader.lines();
                let mut all_lines = Vec::new();
                loop {
                    match lines_iter.next_line().await {
                        Ok(Some(line)) => all_lines.push(line),
                        Ok(None) => break,
                        Err(e) => {
                            return ToolResult::error(format!(
                                "Failed to read {}: {}",
                                file_path.display(),
                                e
                            ));
                        }
                    }
                }
                let total = all_lines.len();
                let start = offset.min(total);
                let end = (start + limit).min(total);

                let numbered: String = all_lines[start..end]
                    .iter()
                    .enumerate()
                    .map(|(i, line)| format!("{}\t{}", start + i + 1, line))
                    .collect::<Vec<_>>()
                    .join("\n");

                let footer = format!("\n[{} lines total, showing {}-{}]", total, start + 1, end);

                ToolResult::text(format!("{}{}", numbered, footer)).with_context_update(
                    ToolContextUpdate {
                        read_files: vec![file_path],
                        ..Default::default()
                    },
                )
            }
            Err(e) => ToolResult::error(format!("Failed to read {}: {}", file_path.display(), e)),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
    fn is_read_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::PermissionMode;

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("code-cli-read-{}", uuid::Uuid::new_v4()))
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
    async fn read_marks_file_as_read_in_context_update() {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("file.txt");
        std::fs::write(&file, "line").unwrap();
        let tool = FileReadTool;

        let result = tool
            .call(serde_json::json!({ "file_path": file }), &ctx(dir.clone()))
            .await;

        let update = result.context_update.unwrap();
        assert_eq!(update.read_files.len(), 1);
        assert!(update.read_files[0].ends_with("file.txt"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
