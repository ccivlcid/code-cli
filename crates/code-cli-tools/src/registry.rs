use crate::traits::Tool;
use code_cli_provider::ToolDefinition;
use std::sync::{Arc, RwLock};

const BUILTIN_SOURCE: &str = "builtin";

/// Runtime tool registry.
///
/// Built-in tools are inserted during startup. MCP tools can be added and
/// removed later, so the registry uses a short-held lock instead of a plain
/// vector. Tool calls clone the `Arc<dyn Tool>` before executing, so no lock is
/// held while a tool runs.
pub struct ToolRegistry {
    tools: RwLock<Vec<ToolEntry>>,
}

#[derive(Clone)]
struct ToolEntry {
    source: String,
    tool: Arc<dyn Tool>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: RwLock::new(Vec::new()),
        }
    }

    pub fn register(&mut self, tool: impl Tool + 'static) -> bool {
        self.register_with_source(BUILTIN_SOURCE, tool)
    }

    pub fn register_mcp(&self, server_name: &str, tool: impl Tool + 'static) -> bool {
        self.register_with_source(&mcp_source(server_name), tool)
    }

    pub fn remove_mcp_server(&self, server_name: &str) -> usize {
        let source = mcp_source(server_name);
        let Ok(mut tools) = self.tools.write() else {
            tracing::error!("tool registry lock poisoned while removing MCP server");
            return 0;
        };
        let before = tools.len();
        tools.retain(|entry| entry.source != source);
        before.saturating_sub(tools.len())
    }

    pub fn find(&self, name: &str) -> Option<Arc<dyn Tool>> {
        let Ok(tools) = self.tools.read() else {
            tracing::error!("tool registry lock poisoned while finding tool");
            return None;
        };
        tools
            .iter()
            .find(|entry| entry.tool.name() == name)
            .map(|entry| entry.tool.clone())
    }

    pub fn tool_definitions(&self) -> Vec<ToolDefinition> {
        self.tool_definitions_for(None)
    }

    pub fn tool_definitions_for(&self, allowed_tools: Option<&[String]>) -> Vec<ToolDefinition> {
        let Ok(tools) = self.tools.read() else {
            tracing::error!("tool registry lock poisoned while listing tool definitions");
            return Vec::new();
        };
        tools
            .iter()
            .filter(|entry| tool_allowed(entry.tool.name(), allowed_tools))
            .map(|entry| ToolDefinition {
                name: entry.tool.name().to_string(),
                description: entry.tool.description().to_string(),
                input_schema: entry.tool.input_schema(),
            })
            .collect()
    }

    pub fn list(&self) -> Vec<Arc<dyn Tool>> {
        let Ok(tools) = self.tools.read() else {
            tracing::error!("tool registry lock poisoned while listing tools");
            return Vec::new();
        };
        tools.iter().map(|entry| entry.tool.clone()).collect()
    }

    fn register_with_source(&self, source: &str, tool: impl Tool + 'static) -> bool {
        let name = tool.name().to_string();
        let Ok(mut tools) = self.tools.write() else {
            tracing::error!("tool registry lock poisoned while registering tool");
            return false;
        };
        if tools.iter().any(|entry| entry.tool.name() == name) {
            tracing::warn!("tool registry ignored duplicate tool name: {}", name);
            return false;
        }
        tools.push(ToolEntry {
            source: source.to_string(),
            tool: Arc::new(tool),
        });
        true
    }
}

fn tool_allowed(name: &str, allowed_tools: Option<&[String]>) -> bool {
    allowed_tools.is_none_or(|allowed| allowed.iter().any(|tool| tool == name))
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

fn mcp_source(server_name: &str) -> String {
    format!("mcp:{server_name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{ToolContext, ToolResult};
    use async_trait::async_trait;

    struct MockTool(&'static str);

    #[async_trait]
    impl Tool for MockTool {
        fn name(&self) -> &str {
            self.0
        }

        fn description(&self) -> &str {
            "mock"
        }

        fn input_schema(&self) -> serde_json::Value {
            serde_json::json!({ "type": "object" })
        }

        async fn call(&self, _input: serde_json::Value, _ctx: &ToolContext) -> ToolResult {
            ToolResult::text("ok")
        }
    }

    #[test]
    fn removes_only_tools_for_one_mcp_server() {
        let mut registry = ToolRegistry::new();
        registry.register(MockTool("Read"));
        registry.register_mcp("a", MockTool("A"));
        registry.register_mcp("b", MockTool("B"));

        let removed = registry.remove_mcp_server("a");

        assert_eq!(removed, 1);
        assert!(registry.find("Read").is_some());
        assert!(registry.find("A").is_none());
        assert!(registry.find("B").is_some());
    }

    #[test]
    fn duplicate_tool_names_are_rejected() {
        let mut registry = ToolRegistry::new();
        assert!(registry.register(MockTool("Read")));

        assert!(!registry.register_mcp("mcp", MockTool("Read")));

        let defs = registry.tool_definitions();
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].name, "Read");
    }
}
