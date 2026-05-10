//! MCP (Model Context Protocol) stdio client.
//!
//! Manages a single child process per server, multiplexing JSON-RPC requests
//! over stdin/stdout. The public API is intentionally small: connect, inspect
//! server metadata, refresh/list tools, call tools, and shut down.

pub mod types;

mod client;
mod config;
mod error;
mod io;
mod lifecycle;
mod pending;

#[cfg(test)]
mod tests;

pub use client::McpClient;
pub use config::McpServerSpec;
pub use error::{McpError, Result};
pub use types::*;
