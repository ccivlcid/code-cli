use std::collections::HashMap;
use std::time::Duration;

/// Subset of `McpServerConfig` needed by this crate.
#[derive(Debug, Clone)]
pub struct McpServerSpec {
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub cwd: Option<std::path::PathBuf>,
    pub request_timeout: Duration,
    pub auto_restart: bool,
}

impl McpServerSpec {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            args: Vec::new(),
            env: HashMap::new(),
            cwd: None,
            request_timeout: Duration::from_secs(30),
            auto_restart: false,
        }
    }
}
