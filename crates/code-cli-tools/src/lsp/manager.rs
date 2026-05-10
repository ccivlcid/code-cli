//! LSP server pool keyed on file extension.
//!
//! `LspManager::new` takes the configured server list; the first call to
//! `get_server`/`pick_workspace_server` for a given extension pays the
//! language-server boot cost, subsequent calls reuse the cached
//! `Arc<LspConnection>`. Cloning the manager shares the underlying pool —
//! the `LspTool` clones it once at construction and never reaches into it
//! directly.

use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::lsp_client::{LspConnection, LspServerConfig};

/// Manager for LSP server connections (one per language/extension).
pub struct LspManager {
    servers: Arc<Mutex<HashMap<String, Arc<LspConnection>>>>,
    configs: Vec<LspServerConfig>,
}

impl LspManager {
    pub fn new(configs: Vec<LspServerConfig>) -> Self {
        Self {
            servers: Arc::new(Mutex::new(HashMap::new())),
            configs,
        }
    }

    /// Get or start the LSP server for a given file extension.
    pub(super) async fn get_server(&self, ext: &str) -> Option<Arc<LspConnection>> {
        let ext_lower = ext.to_lowercase();

        // Check if already running
        {
            let servers = self.servers.lock().await;
            if let Some(conn) = servers.get(&ext_lower) {
                return Some(Arc::clone(conn));
            }
        }

        // Find matching config
        let config = self
            .configs
            .iter()
            .find(|c| c.extensions.iter().any(|e| e.to_lowercase() == ext_lower))?;

        // Start server
        match LspConnection::start(config.clone()).await {
            Ok(conn) => {
                let conn = Arc::new(conn);
                let mut servers = self.servers.lock().await;
                servers.insert(ext_lower, Arc::clone(&conn));
                Some(conn)
            }
            Err(e) => {
                tracing::warn!("Failed to start LSP server for .{}: {}", ext, e);
                None
            }
        }
    }

    /// Get or lazily start the LSP server for the given file extension.
    ///
    /// Returns `None` if no server is configured for that extension or if the
    /// server fails to start. The first call for an extension pays the
    /// language-server boot cost; subsequent calls reuse the cached
    /// connection.
    pub async fn get_or_start_for_extension(&self, ext: &str) -> Option<Arc<LspConnection>> {
        self.get_server(ext).await
    }

    /// Pick a server for workspace-wide queries. If `lang_hint` is given, use
    /// it as a file extension; otherwise fall back to the first configured
    /// server. Returns `None` if no servers are configured.
    pub(super) async fn pick_workspace_server(
        &self,
        lang_hint: Option<&str>,
    ) -> Option<Arc<LspConnection>> {
        if let Some(ext) = lang_hint
            && let Some(conn) = self.get_server(ext).await
        {
            return Some(conn);
        }
        let first_ext = self.configs.first()?.extensions.first()?.clone();
        self.get_server(&first_ext).await
    }
}

impl Clone for LspManager {
    fn clone(&self) -> Self {
        Self {
            servers: Arc::clone(&self.servers),
            configs: self.configs.clone(),
        }
    }
}
