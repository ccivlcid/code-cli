use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin};
use tokio::sync::{Mutex, RwLock, oneshot};
use tokio::task::JoinHandle;

use crate::config::McpServerSpec;
use crate::error::{McpError, Result, is_recoverable};
use crate::pending::PendingGuard;
use crate::types::*;

pub(super) type ReplySlot = oneshot::Sender<std::result::Result<Value, JsonRpcError>>;
pub(super) const PROTOCOL_VERSION: &str = "2024-11-05";

pub struct McpClient {
    pub(super) name: String,
    pub(super) spec: McpServerSpec,
    pub(super) stdin: Mutex<Option<ChildStdin>>,
    pub(super) pending: Arc<Mutex<HashMap<u64, ReplySlot>>>,
    pub(super) next_id: AtomicU64,
    pub(super) tools: RwLock<Vec<McpToolDefinition>>,
    pub(super) server_info: RwLock<Option<ServerInfo>>,
    pub(super) capabilities: RwLock<ServerCapabilities>,
    pub(super) dead: Arc<AtomicBool>,
    pub(super) task_handles: std::sync::Mutex<Vec<JoinHandle<()>>>,
    pub(super) child: Mutex<Option<Child>>,
}

impl McpClient {
    pub async fn connect(name: &str, spec: &McpServerSpec) -> Result<Arc<Self>> {
        let (child, stdin, stdout, stderr) = Self::open_transport(name, spec)?;
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let dead = Arc::new(AtomicBool::new(false));
        let client = Arc::new(Self::new(name, spec, child, stdin, pending, dead));

        client.install_observers(stdout, stderr)?;
        if let Err(e) = client.complete_handshake().await {
            client.shutdown().await;
            return Err(e);
        }
        Ok(client)
    }

    pub async fn server_info(&self) -> Option<ServerInfo> {
        self.server_info.read().await.clone()
    }

    pub async fn tools(&self) -> Vec<McpToolDefinition> {
        self.tools.read().await.clone()
    }

    pub async fn capabilities(&self) -> ServerCapabilities {
        self.capabilities.read().await.clone()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_dead(&self) -> bool {
        self.dead.load(Ordering::Relaxed)
    }

    pub async fn refresh_tools(self: &Arc<Self>) -> Result<()> {
        let result = self.request("tools/list", None).await?;
        let tools = result
            .get("tools")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        *self.tools.write().await = self.parse_tool_definitions(tools);
        Ok(())
    }

    pub async fn call_tool(
        self: &Arc<Self>,
        name: &str,
        arguments: Value,
    ) -> Result<McpToolResult> {
        match self.try_call_tool(name, arguments.clone()).await {
            Err(e) if self.spec.auto_restart && is_recoverable(&e) => {
                tracing::warn!(
                    server = %self.name,
                    "auto-restart triggered by recoverable error during call_tool: {}",
                    e
                );
                self.respawn().await?;
                self.try_call_tool(name, arguments).await
            }
            other => other,
        }
    }

    async fn try_call_tool(
        self: &Arc<Self>,
        name: &str,
        arguments: Value,
    ) -> Result<McpToolResult> {
        let params = serde_json::json!({ "name": name, "arguments": arguments });
        let result = self.request("tools/call", Some(params)).await?;
        Ok(serde_json::from_value(result)?)
    }

    pub(super) async fn request(
        self: &Arc<Self>,
        method: &str,
        params: Option<Value>,
    ) -> Result<Value> {
        self.ensure_running()?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = self.request_payload(id, method, params)?;
        let rx = self.register_pending(id).await;
        let mut guard = PendingGuard::new(id, Arc::downgrade(self));

        if let Err(e) = self.write_payload(&payload).await {
            self.abort_failed_write(id, &mut guard).await;
            return Err(e);
        }

        self.await_response(rx, guard).await
    }

    pub(super) async fn notify(&self, method: &str, params: Option<Value>) -> Result<()> {
        if self.dead.load(Ordering::Relaxed) {
            return Ok(());
        }
        let msg = JsonRpcNotification {
            jsonrpc: JSONRPC_VERSION,
            method,
            params,
        };
        self.write_payload(&(serde_json::to_string(&msg)? + "\n"))
            .await
    }

    pub(super) async fn write_payload(&self, payload: &str) -> Result<()> {
        let mut guard = self.stdin.lock().await;
        let stdin = guard
            .as_mut()
            .ok_or_else(|| McpError::NotRunning(self.name.clone()))?;
        if let Err(source) = stdin.write_all(payload.as_bytes()).await {
            return Err(McpError::Transport {
                server: self.name.clone(),
                source,
            });
        }
        if let Err(source) = stdin.flush().await {
            return Err(McpError::Transport {
                server: self.name.clone(),
                source,
            });
        }
        Ok(())
    }

    pub(super) async fn initialize(self: &Arc<Self>) -> Result<()> {
        let params = serde_json::json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "code-cli", "version": env!("CARGO_PKG_VERSION") }
        });
        let parsed: InitializeResult =
            serde_json::from_value(self.request("initialize", Some(params)).await?)?;
        self.record_initialize_result(parsed).await?;
        self.notify("notifications/initialized", None).await
    }

    pub(super) fn protocol_error(&self, message: impl Into<String>) -> McpError {
        McpError::Protocol {
            server: self.name.clone(),
            message: message.into(),
        }
    }

    fn new(
        name: &str,
        spec: &McpServerSpec,
        child: Child,
        stdin: ChildStdin,
        pending: Arc<Mutex<HashMap<u64, ReplySlot>>>,
        dead: Arc<AtomicBool>,
    ) -> Self {
        Self {
            name: name.to_string(),
            spec: spec.clone(),
            stdin: Mutex::new(Some(stdin)),
            pending,
            next_id: AtomicU64::new(1),
            tools: RwLock::new(Vec::new()),
            server_info: RwLock::new(None),
            capabilities: RwLock::new(ServerCapabilities::default()),
            dead,
            task_handles: std::sync::Mutex::new(Vec::new()),
            child: Mutex::new(Some(child)),
        }
    }

    fn parse_tool_definitions(&self, tools: Vec<Value>) -> Vec<McpToolDefinition> {
        tools
            .into_iter()
            .filter_map(|raw| match serde_json::from_value::<McpToolDefinition>(raw) {
                Ok(def) => Some(def),
                Err(e) => {
                    tracing::warn!(server = %self.name, "skipping malformed tool definition: {}", e);
                    None
                }
            })
            .collect()
    }

    fn ensure_running(&self) -> Result<()> {
        if self.dead.load(Ordering::Relaxed) {
            Err(McpError::NotRunning(self.name.clone()))
        } else {
            Ok(())
        }
    }

    fn request_payload(&self, id: u64, method: &str, params: Option<Value>) -> Result<String> {
        let req = JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION,
            id,
            method,
            params,
        };
        Ok(serde_json::to_string(&req)? + "\n")
    }

    async fn register_pending(
        &self,
        id: u64,
    ) -> oneshot::Receiver<std::result::Result<Value, JsonRpcError>> {
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        rx
    }

    async fn abort_failed_write(&self, id: u64, guard: &mut PendingGuard) {
        guard.complete();
        self.pending.lock().await.remove(&id);
        self.dead.store(true, Ordering::Relaxed);
    }

    async fn await_response(
        &self,
        rx: oneshot::Receiver<std::result::Result<Value, JsonRpcError>>,
        mut guard: PendingGuard,
    ) -> Result<Value> {
        match tokio::time::timeout(self.spec.request_timeout, rx).await {
            Ok(Ok(Ok(value))) => {
                guard.complete();
                Ok(value)
            }
            Ok(Ok(Err(rpc_err))) => {
                guard.complete();
                Err(McpError::Server {
                    server: self.name.clone(),
                    code: rpc_err.code,
                    message: rpc_err.message,
                    data: rpc_err.data,
                })
            }
            Ok(Err(_)) => {
                guard.complete();
                Err(McpError::ConnectionLost {
                    server: self.name.clone(),
                })
            }
            Err(_) => {
                self.pending.lock().await.remove(&guard.id);
                Err(McpError::Timeout {
                    server: self.name.clone(),
                    timeout_secs: self.spec.request_timeout.as_secs(),
                })
            }
        }
    }

    async fn record_initialize_result(&self, parsed: InitializeResult) -> Result<()> {
        if parsed.protocol_version != PROTOCOL_VERSION {
            tracing::warn!(
                server = %self.name,
                client_version = PROTOCOL_VERSION,
                server_version = %parsed.protocol_version,
                "MCP protocol version mismatch - proceeding optimistically",
            );
        }
        *self.server_info.write().await = Some(parsed.server_info.clone());
        *self.capabilities.write().await = parsed.capabilities;
        tracing::info!(
            server = %self.name,
            impl = %parsed.server_info.name,
            version = %parsed.server_info.version,
            "MCP handshake complete",
        );
        Ok(())
    }
}
