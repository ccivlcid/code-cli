//! Minimal JSON-RPC over stdio LSP client.
//!
//! Implements the LSP message framing protocol (Content-Length headers)
//! and provides request/notification methods for communicating with
//! language servers via stdin/stdout.

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, oneshot};

/// Configuration for an LSP server.
#[derive(Debug, Clone)]
pub struct LspServerConfig {
    pub command: String,
    pub args: Vec<String>,
    pub extensions: Vec<String>,
    pub root_dir: PathBuf,
}

/// A running LSP server connection.
pub struct LspConnection {
    stdin: Arc<Mutex<tokio::process::ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next_id: Arc<AtomicU64>,
    _child: Child,
    pub config: LspServerConfig,
    opened_files: Arc<Mutex<Vec<String>>>,
}

impl LspConnection {
    /// Start an LSP server and perform the initialize handshake.
    pub async fn start(config: LspServerConfig) -> Result<Self> {
        let mut child = Command::new(&config.command)
            .args(&config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .current_dir(&config.root_dir)
            .spawn()
            .with_context(|| format!("Failed to start LSP server: {}", config.command))?;

        let stdin = child.stdin.take().context("No stdin")?;
        let stdout = child.stdout.take().context("No stdout")?;

        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let conn = Self {
            stdin: Arc::new(Mutex::new(stdin)),
            pending: Arc::clone(&pending),
            next_id: Arc::new(AtomicU64::new(1)),
            _child: child,
            config,
            opened_files: Arc::new(Mutex::new(Vec::new())),
        };

        // Spawn reader task
        let pending_clone = pending;
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_message(&mut reader).await {
                    Ok(Some(msg)) => {
                        if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                            let mut map = pending_clone.lock().await;
                            if let Some(tx) = map.remove(&id) {
                                let result = msg.get("result").cloned().unwrap_or(Value::Null);
                                let _ = tx.send(result);
                            }
                        }
                        // Ignore notifications from server
                    }
                    Ok(None) => break, // EOF
                    Err(_) => break,
                }
            }
        });

        // Send initialize
        let init_params = json!({
            "processId": std::process::id(),
            "rootUri": format!("file:///{}", conn.config.root_dir.display().to_string().replace('\\', "/").trim_start_matches('/')),
            "capabilities": {
                "textDocument": {
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "definition": { "linkSupport": true },
                    "references": {},
                    "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
                    "callHierarchy": {}
                }
            },
            "workspaceFolders": [{
                "uri": format!("file:///{}", conn.config.root_dir.display().to_string().replace('\\', "/").trim_start_matches('/')),
                "name": conn.config.root_dir.file_name().and_then(|n| n.to_str()).unwrap_or("workspace")
            }]
        });

        let _init_result = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            conn.request("initialize", init_params),
        )
        .await
        .context("LSP initialize timed out")?
        .context("LSP initialize failed")?;

        // Send initialized notification
        conn.notify("initialized", json!({})).await?;

        Ok(conn)
    }

    /// Send a JSON-RPC request and wait for the response.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let msg = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });

        let (tx, rx) = oneshot::channel();
        {
            let mut map = self.pending.lock().await;
            map.insert(id, tx);
        }

        write_message(&self.stdin, &msg).await?;

        let result = tokio::time::timeout(std::time::Duration::from_secs(15), rx)
            .await
            .context("LSP request timed out")?
            .context("LSP response channel closed")?;

        Ok(result)
    }

    /// Send a JSON-RPC notification (no response expected).
    pub async fn notify(&self, method: &str, params: Value) -> Result<()> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        write_message(&self.stdin, &msg).await
    }

    /// Open a file on the LSP server (textDocument/didOpen).
    pub async fn open_file(&self, file_path: &Path) -> Result<()> {
        let uri = path_to_uri(file_path);
        {
            let files = self.opened_files.lock().await;
            if files.contains(&uri) {
                return Ok(()); // Already open
            }
        }

        let content = tokio::fs::read_to_string(file_path)
            .await
            .with_context(|| format!("Failed to read {}", file_path.display()))?;

        let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let lang_id = extension_to_language_id(ext);

        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri,
                    "languageId": lang_id,
                    "version": 1,
                    "text": content
                }
            }),
        )
        .await?;

        self.opened_files.lock().await.push(uri);
        Ok(())
    }

    /// Send shutdown and exit to the LSP server.
    pub async fn shutdown(&self) -> Result<()> {
        let _ = self.request("shutdown", Value::Null).await;
        let _ = self.notify("exit", Value::Null).await;
        Ok(())
    }
}

/// Read a single LSP message from the reader.
async fn read_message<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> Result<Option<Value>> {
    let mut content_length: usize = 0;
    let mut header_line = String::new();

    // Read headers
    loop {
        header_line.clear();
        let bytes_read = reader.read_line(&mut header_line).await?;
        if bytes_read == 0 {
            return Ok(None); // EOF
        }
        let trimmed = header_line.trim();
        if trimmed.is_empty() {
            break; // End of headers
        }
        if let Some(len_str) = trimmed.strip_prefix("Content-Length:") {
            content_length = len_str.trim().parse().unwrap_or(0);
        }
    }

    if content_length == 0 {
        return Ok(None);
    }

    // Read body
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).await?;
    let msg: Value = serde_json::from_slice(&body)?;
    Ok(Some(msg))
}

/// Write a single LSP message.
async fn write_message(stdin: &Mutex<tokio::process::ChildStdin>, msg: &Value) -> Result<()> {
    let body = serde_json::to_string(msg)?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut stdin = stdin.lock().await;
    stdin.write_all(header.as_bytes()).await?;
    stdin.write_all(body.as_bytes()).await?;
    stdin.flush().await?;
    Ok(())
}

/// Convert a file path to a file:// URI.
pub fn path_to_uri(path: &Path) -> String {
    let abs = if path.is_absolute() {
        path.to_string_lossy().to_string()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_string()
    };
    let normalized = abs.replace('\\', "/");
    let trimmed = normalized.trim_start_matches('/');
    format!("file:///{}", trimmed)
}

/// Convert a file:// URI back to a file path.
pub fn uri_to_path(uri: &str) -> PathBuf {
    let path = uri
        .strip_prefix("file:///")
        .unwrap_or(uri.strip_prefix("file://").unwrap_or(uri));
    // On Windows, file:///C:/... → C:/...
    PathBuf::from(path.replace('/', std::path::MAIN_SEPARATOR_STR))
}

/// Map file extension to LSP language identifier.
fn extension_to_language_id(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "py" | "pyw" => "python",
        "go" => "go",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "kt" | "kts" => "kotlin",
        "lua" => "lua",
        "zig" => "zig",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "html" | "htm" => "html",
        "css" | "scss" | "less" => "css",
        "md" | "markdown" => "markdown",
        "sql" => "sql",
        "sh" | "bash" | "zsh" => "shellscript",
        _ => "plaintext",
    }
}
