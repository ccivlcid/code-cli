//! `LspTool` — the model-callable surface.
//!
//! Validates the request, picks the right server via [`super::manager`],
//! ensures the file is open on the server, then dispatches to one of the
//! `handle_*` functions in [`super::handlers`]. `workspaceSymbol` skips
//! the file-open step because it's a workspace-wide query.

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::lsp_client::path_to_uri;
use crate::traits::{Tool, ToolContext, ToolResult};

use super::format::{
    extract_end_position, extract_position, format_workspace_symbols, resolve_path,
};
use super::handlers::{
    handle_code_action, handle_definition, handle_diagnostics, handle_document_symbols,
    handle_hover, handle_prepare_rename, handle_references,
};
use super::manager::LspManager;

pub struct LspTool {
    manager: LspManager,
}

impl LspTool {
    pub fn new(manager: LspManager) -> Self {
        Self { manager }
    }

    /// Implement `workspaceSymbol` — query without a file path.
    async fn handle_workspace_symbol(&self, input: &Value, ctx: &ToolContext) -> ToolResult {
        let query = match input.get("query").and_then(|v| v.as_str()) {
            Some(q) if !q.trim().is_empty() => q.to_string(),
            _ => return ToolResult::error("workspaceSymbol requires non-empty 'query'"),
        };
        let lang = input.get("language").and_then(|v| v.as_str());
        let conn = match self.manager.pick_workspace_server(lang).await {
            Some(c) => c,
            None => {
                return ToolResult::error(
                    "No LSP server configured. Add an [lsp.<name>] block to config.toml.",
                );
            }
        };
        let params = json!({ "query": query });
        match conn.request("workspace/symbol", params).await {
            Ok(result) => {
                if result.is_null() || result.as_array().is_some_and(|a| a.is_empty()) {
                    return ToolResult::text(format!("No workspace symbols matched '{}'.", query));
                }
                ToolResult::text(format_workspace_symbols(&result, &ctx.cwd))
            }
            Err(e) => ToolResult::error(format!("LSP workspace/symbol request failed: {}", e)),
        }
    }
}

#[async_trait]
impl Tool for LspTool {
    fn name(&self) -> &str {
        "LSP"
    }

    fn description(&self) -> &str {
        "Use Language Server Protocol for code intelligence. \
Read-only operations: goToDefinition, findReferences, hover, documentSymbol, \
workspaceSymbol (workspace-wide search by name), prepareRename (verify a \
position supports rename and report the symbol range), codeAction (list quick \
fixes / refactor actions at a range), diagnostics (pull current diagnostics \
for a file). Use `query` for workspaceSymbol, `newName` is reserved for \
future write-side rename support."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["operation"],
            "properties": {
                "operation": {
                    "type": "string",
                    "enum": [
                        "goToDefinition",
                        "findReferences",
                        "hover",
                        "documentSymbol",
                        "workspaceSymbol",
                        "prepareRename",
                        "codeAction",
                        "diagnostics"
                    ],
                    "description": "The LSP operation to perform"
                },
                "filePath": {
                    "type": "string",
                    "description": "Absolute or relative path to the file. Required for all ops except workspaceSymbol."
                },
                "line": {
                    "type": "number",
                    "description": "1-based line number (required for position-based ops)"
                },
                "character": {
                    "type": "number",
                    "description": "1-based character offset (required for position-based ops)"
                },
                "endLine": {
                    "type": "number",
                    "description": "Optional 1-based end line for codeAction range; defaults to `line`"
                },
                "endCharacter": {
                    "type": "number",
                    "description": "Optional 1-based end character for codeAction range; defaults to `character`"
                },
                "query": {
                    "type": "string",
                    "description": "Symbol name fragment for workspaceSymbol (case-insensitive substring)"
                },
                "language": {
                    "type": "string",
                    "description": "Optional file extension hint for workspaceSymbol (e.g. \"rs\", \"ts\"). Defaults to first configured server."
                }
            }
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> ToolResult {
        let operation = match input.get("operation").and_then(|v| v.as_str()) {
            Some(op) => op,
            None => return ToolResult::error("Missing required 'operation' parameter"),
        };

        // workspaceSymbol does not need a filePath. Resolve a server based on
        // the optional `language` hint or fall back to the first configured.
        if operation == "workspaceSymbol" {
            return self.handle_workspace_symbol(&input, ctx).await;
        }

        let file_path_str = match input.get("filePath").and_then(|v| v.as_str()) {
            Some(fp) => fp,
            None => {
                return ToolResult::error(format!("'{}' requires 'filePath' parameter", operation));
            }
        };

        let file_path = match crate::traits::validate_file_path(
            &resolve_path(file_path_str, &ctx.cwd),
            &ctx.cwd,
        ) {
            Ok(path) => path,
            Err(e) => return ToolResult::error(e),
        };
        if !file_path.exists() {
            return ToolResult::error(format!("File not found: {}", file_path.display()));
        }

        let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");

        let conn = match self.manager.get_or_start_for_extension(ext).await {
            Some(c) => c,
            None => {
                return ToolResult::error(format!(
                    "No LSP server configured for .{} files. Configure LSP servers in config.toml.",
                    ext
                ));
            }
        };

        // Ensure file is open on the server
        if let Err(e) = conn.open_file(&file_path).await {
            return ToolResult::error(format!("Failed to open file on LSP server: {}", e));
        }

        // Small delay to let server process the file
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        let uri = path_to_uri(&file_path);

        match operation {
            "goToDefinition" => {
                let (line, char) = match extract_position(&input) {
                    Some(pos) => pos,
                    None => {
                        return ToolResult::error(
                            "goToDefinition requires 'line' and 'character' parameters",
                        );
                    }
                };
                handle_definition(&conn, &uri, line, char, &ctx.cwd).await
            }
            "findReferences" => {
                let (line, char) = match extract_position(&input) {
                    Some(pos) => pos,
                    None => {
                        return ToolResult::error(
                            "findReferences requires 'line' and 'character' parameters",
                        );
                    }
                };
                handle_references(&conn, &uri, line, char, &ctx.cwd).await
            }
            "hover" => {
                let (line, char) = match extract_position(&input) {
                    Some(pos) => pos,
                    None => {
                        return ToolResult::error(
                            "hover requires 'line' and 'character' parameters",
                        );
                    }
                };
                handle_hover(&conn, &uri, line, char).await
            }
            "documentSymbol" => handle_document_symbols(&conn, &uri).await,
            "prepareRename" => {
                let (line, char) = match extract_position(&input) {
                    Some(pos) => pos,
                    None => {
                        return ToolResult::error(
                            "prepareRename requires 'line' and 'character' parameters",
                        );
                    }
                };
                handle_prepare_rename(&conn, &uri, line, char).await
            }
            "codeAction" => {
                let (line, char) = match extract_position(&input) {
                    Some(pos) => pos,
                    None => {
                        return ToolResult::error(
                            "codeAction requires 'line' and 'character' parameters",
                        );
                    }
                };
                let (end_line, end_char) = extract_end_position(&input).unwrap_or((line, char));
                handle_code_action(&conn, &uri, line, char, end_line, end_char).await
            }
            "diagnostics" => handle_diagnostics(&conn, &uri, &ctx.cwd).await,
            _ => ToolResult::error(format!("Unknown operation: {}", operation)),
        }
    }

    fn is_read_only(&self) -> bool {
        true
    }
    fn is_concurrency_safe(&self) -> bool {
        true
    }
}
