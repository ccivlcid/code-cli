use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("MCP server '{0}' is not running")]
    NotRunning(String),

    #[error("MCP server '{server}' connection lost while awaiting reply")]
    ConnectionLost { server: String },

    #[error("MCP request to '{server}' timed out after {timeout_secs}s")]
    Timeout { server: String, timeout_secs: u64 },

    #[error("MCP server '{server}' returned error {code}: {message}")]
    Server {
        server: String,
        code: i64,
        message: String,
        data: Option<Value>,
    },

    #[error("Failed to spawn MCP server '{server}' ({command}): {source}")]
    Spawn {
        server: String,
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("MCP transport error talking to '{server}': {source}")]
    Transport {
        server: String,
        #[source]
        source: std::io::Error,
    },

    #[error("MCP protocol error from '{server}': {message}")]
    Protocol { server: String, message: String },

    #[error("MCP serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, McpError>;

pub(crate) fn is_recoverable(err: &McpError) -> bool {
    matches!(
        err,
        McpError::NotRunning(_) | McpError::ConnectionLost { .. } | McpError::Transport { .. }
    )
}
