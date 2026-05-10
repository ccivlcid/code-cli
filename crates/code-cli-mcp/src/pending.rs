use std::sync::Arc;

use crate::client::McpClient;
use crate::types::JSONRPC_VERSION;

pub(super) struct PendingGuard {
    pub(super) id: u64,
    client: std::sync::Weak<McpClient>,
    completed: bool,
}

impl PendingGuard {
    pub(super) fn new(id: u64, client: std::sync::Weak<McpClient>) -> Self {
        Self {
            id,
            client,
            completed: false,
        }
    }

    pub(super) fn complete(&mut self) {
        self.completed = true;
    }
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let id = self.id;
        let weak = self.client.clone();
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        handle.spawn(async move {
            if let Some(client) = weak.upgrade() {
                cancel_abandoned_request(client, id).await;
            }
        });
    }
}

async fn cancel_abandoned_request(client: Arc<McpClient>, id: u64) {
    client.pending.lock().await.remove(&id);
    if client.is_dead() {
        return;
    }
    let payload = serde_json::json!({
        "jsonrpc": JSONRPC_VERSION,
        "method": "notifications/cancelled",
        "params": {
            "requestId": id,
            "reason": "request abandoned by client"
        }
    });
    if let Ok(text) = serde_json::to_string(&payload) {
        let _ = client.write_payload(&(text + "\n")).await;
    }
}
