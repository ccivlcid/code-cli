//! `Tool` adapter that exposes a single MCP-server tool to the registry.
//!
//! Each `McpTool` wraps **one** tool advertised by **one** MCP server. The
//! shared [`code_cli_mcp::McpClient`] is held inside an `Arc` (no external
//! `Mutex` needed — the client multiplexes safely on its own).
//!
//! Read-only and concurrency-safe flags are derived from the server's
//! `annotations` block (MCP 2024-11-05). When the server omits annotations
//! we fall back to the safe-default of treating the tool as mutating and
//! sequential.

use std::sync::Arc;

use async_trait::async_trait;

use crate::traits::{Tool, ToolContext, ToolResult};

/// Tool surface for one MCP-advertised tool.
pub struct McpTool {
    tool_name: String,
    server_name: String,
    description: String,
    schema: serde_json::Value,
    is_read_only: bool,
    is_concurrency_safe: bool,
    client: Arc<code_cli_mcp::McpClient>,
}

impl McpTool {
    /// Construct a wrapper. `annotations` may come straight from
    /// [`code_cli_mcp::McpToolDefinition::annotations`] — `None` is the safe path
    /// where the runtime treats the tool as not concurrency-safe and not
    /// read-only.
    pub fn new(
        tool_name: String,
        server_name: String,
        description: String,
        schema: serde_json::Value,
        annotations: Option<&code_cli_mcp::ToolAnnotations>,
        client: Arc<code_cli_mcp::McpClient>,
    ) -> Self {
        let is_read_only = annotations.map(|a| a.is_read_only()).unwrap_or(false);
        let is_concurrency_safe = annotations
            .map(|a| a.is_concurrency_safe())
            .unwrap_or(false);
        Self {
            tool_name,
            server_name,
            description,
            schema,
            is_read_only,
            is_concurrency_safe,
            client,
        }
    }
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.tool_name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn input_schema(&self) -> serde_json::Value {
        self.schema.clone()
    }

    async fn call(&self, input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
        match self.client.call_tool(&self.tool_name, input).await {
            Ok(result) => {
                // Render every content block to a flat-text representation
                // (image/audio/resource fall back to placeholders so the
                // model still sees what came back).
                let text: String = result
                    .content
                    .iter()
                    .filter_map(|c| c.as_display_text())
                    .collect::<Vec<_>>()
                    .join("\n");
                if result.is_error {
                    ToolResult::error(text)
                } else {
                    ToolResult::text(text)
                }
            }
            Err(e) => ToolResult::error(format!("MCP error ({}): {}", self.server_name, e)),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        self.is_concurrency_safe
    }

    fn is_read_only(&self) -> bool {
        self.is_read_only
    }
}

// 주: McpTool 단위 테스트는 실제 child process 없이 Arc<McpClient>를 만들 수
// 없어 의미 있는 단위 테스트가 어렵다. annotation → flag 매핑은 code_cli_mcp의
// `ToolAnnotations::is_read_only` / `is_concurrency_safe` 단에서 이미 커버된다.
