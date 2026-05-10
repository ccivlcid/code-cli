use crate::ToolRegistry;
use crate::mcp_tool::McpTool;
use anyhow::Result;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpServerRuntimeConfig {
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub cwd: Option<PathBuf>,
    pub timeout_secs: u64,
    pub auto_restart: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpLoadReport {
    pub tool_count: usize,
    pub removed_tool_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServerStatus {
    pub connected: bool,
    pub tool_count: usize,
}

#[derive(Default)]
pub struct McpRuntime {
    clients: tokio::sync::RwLock<HashMap<String, Arc<code_cli_mcp::McpClient>>>,
}

impl McpRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn connect_server(
        &self,
        name: &str,
        config: &McpServerRuntimeConfig,
        registry: &ToolRegistry,
    ) -> Result<McpLoadReport> {
        let spec = config.to_spec();
        let client = code_cli_mcp::McpClient::connect(name, &spec).await?;
        let tool_defs = client.tools().await;
        let removed_tool_count = self
            .replace_registered_client(name, client.clone(), registry)
            .await;
        let mut registered_tool_count = 0;
        for tool_def in &tool_defs {
            if registry.register_mcp(
                name,
                McpTool::new(
                    tool_def.name.clone(),
                    name.to_string(),
                    tool_def.description.clone().unwrap_or_default(),
                    tool_def.input_schema.clone(),
                    tool_def.annotations.as_ref(),
                    client.clone(),
                ),
            ) {
                registered_tool_count += 1;
            }
        }
        Ok(McpLoadReport {
            tool_count: registered_tool_count,
            removed_tool_count,
        })
    }

    pub async fn remove_server(&self, name: &str, registry: &ToolRegistry) -> usize {
        let old_client = self.clients.write().await.remove(name);
        let removed_tool_count = registry.remove_mcp_server(name);
        if let Some(client) = old_client {
            client.shutdown().await;
        }
        removed_tool_count
    }

    pub async fn statuses(&self) -> HashMap<String, McpServerStatus> {
        let clients = self
            .clients
            .read()
            .await
            .iter()
            .map(|(name, client)| (name.clone(), client.clone()))
            .collect::<Vec<_>>();
        let mut statuses = HashMap::new();
        for (name, client) in clients {
            statuses.insert(
                name,
                McpServerStatus {
                    connected: !client.is_dead(),
                    tool_count: client.tools().await.len(),
                },
            );
        }
        statuses
    }

    async fn replace_registered_client(
        &self,
        name: &str,
        new_client: Arc<code_cli_mcp::McpClient>,
        registry: &ToolRegistry,
    ) -> usize {
        let old_client = {
            let mut clients = self.clients.write().await;
            clients.insert(name.to_string(), new_client)
        };
        let removed_tool_count = registry.remove_mcp_server(name);
        if let Some(client) = old_client {
            client.shutdown().await;
        }
        removed_tool_count
    }
}

impl McpServerRuntimeConfig {
    fn to_spec(&self) -> code_cli_mcp::McpServerSpec {
        code_cli_mcp::McpServerSpec {
            command: self.command.clone(),
            args: self.args.clone(),
            env: self.env.clone(),
            cwd: self.cwd.clone(),
            request_timeout: Duration::from_secs(self.timeout_secs),
            auto_restart: self.auto_restart,
        }
    }
}
