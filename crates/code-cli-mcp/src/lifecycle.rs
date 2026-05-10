use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::client::{McpClient, ReplySlot};
use crate::config::McpServerSpec;
use crate::error::{McpError, Result};
use crate::io::{reader_loop, stderr_loop};
use crate::types::JsonRpcError;

impl McpClient {
    pub(super) fn open_transport(
        name: &str,
        spec: &McpServerSpec,
    ) -> Result<(Child, ChildStdin, ChildStdout, ChildStderr)> {
        let mut child = Self::spawn_child(name, spec)?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| child_pipe_error(name, "stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| child_pipe_error(name, "stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| child_pipe_error(name, "stderr"))?;
        Ok((child, stdin, stdout, stderr))
    }

    pub(super) fn spawn_child(name: &str, spec: &McpServerSpec) -> Result<Child> {
        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args);
        cmd.stdin(Stdio::piped());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd.kill_on_drop(true);
        if let Some(cwd) = &spec.cwd {
            cmd.current_dir(cwd);
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        cmd.spawn().map_err(|source| McpError::Spawn {
            server: name.to_string(),
            command: spec.command.clone(),
            source,
        })
    }

    pub(super) fn install_observers(
        self: &Arc<Self>,
        stdout: ChildStdout,
        stderr: ChildStderr,
    ) -> Result<()> {
        let reader = tokio::spawn(reader_loop(
            stdout,
            self.pending.clone(),
            Arc::downgrade(self),
            self.dead.clone(),
            self.name.clone(),
        ));
        let stderr_task = tokio::spawn(stderr_loop(stderr, self.name.clone()));
        self.push_task_handles(vec![reader, stderr_task])
    }

    pub(super) async fn complete_handshake(self: &Arc<Self>) -> Result<()> {
        self.initialize().await?;
        self.refresh_tools().await
    }

    pub async fn shutdown(&self) {
        if self.dead.swap(true, Ordering::Relaxed) {
            return;
        }
        *self.stdin.lock().await = None;
        Self::drain_pending(&self.pending, shutdown_error(&self.name)).await;
        self.wait_or_kill_child().await;
    }

    pub(super) async fn respawn(self: &Arc<Self>) -> Result<()> {
        self.abort_observers()?;
        *self.child.lock().await = None;
        Self::drain_pending(&self.pending, reset_error(&self.name)).await;
        self.retry_respawn().await
    }

    pub(super) async fn respawn_attempt(self: &Arc<Self>) -> Result<()> {
        let (child, stdin, stdout, stderr) = Self::open_transport(&self.name, &self.spec)?;
        *self.stdin.lock().await = Some(stdin);
        *self.child.lock().await = Some(child);
        self.dead.store(false, Ordering::Relaxed);
        self.install_observers(stdout, stderr)?;
        self.complete_handshake().await.inspect_err(|_| {
            self.dead.store(true, Ordering::Relaxed);
        })
    }

    pub(super) fn push_task_handles(&self, handles: Vec<JoinHandle<()>>) -> Result<()> {
        let mut guard = self.task_handles.lock().map_err(|_| {
            self.protocol_error("task_handles mutex poisoned while storing observer tasks")
        })?;
        guard.extend(handles);
        Ok(())
    }

    pub(super) fn drain_task_handles(&self) -> Result<Vec<JoinHandle<()>>> {
        let mut guard = self.task_handles.lock().map_err(|_| {
            self.protocol_error("task_handles mutex poisoned while draining observer tasks")
        })?;
        Ok(guard.drain(..).collect())
    }

    pub(super) async fn drain_pending(
        pending: &Arc<Mutex<HashMap<u64, ReplySlot>>>,
        reason: JsonRpcError,
    ) {
        let drained: Vec<(u64, ReplySlot)> = pending.lock().await.drain().collect();
        for (_, tx) in drained {
            let _ = tx.send(Err(reason.clone()));
        }
    }

    async fn wait_or_kill_child(&self) {
        let Some(mut child) = self.child.lock().await.take() else {
            return;
        };
        match tokio::time::timeout(Duration::from_secs(2), child.wait()).await {
            Ok(Ok(status)) => {
                tracing::debug!(server = %self.name, "child exited with {:?}", status.code())
            }
            Ok(Err(e)) => tracing::debug!(server = %self.name, "child wait error: {}", e),
            Err(_) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                tracing::debug!(server = %self.name, "child force-killed after timeout");
            }
        }
    }

    fn abort_observers(&self) -> Result<()> {
        for handle in self.drain_task_handles()? {
            handle.abort();
        }
        Ok(())
    }

    async fn retry_respawn(self: &Arc<Self>) -> Result<()> {
        let mut delay = Duration::from_millis(500);
        for attempt in 1..=3u32 {
            match self.respawn_attempt().await {
                Ok(()) => return Ok(()),
                Err(e) if attempt < 3 => {
                    tracing::warn!(
                        server = %self.name,
                        attempt,
                        "respawn attempt failed: {} - retrying in {:?}",
                        e,
                        delay
                    );
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(Duration::from_secs(8));
                }
                Err(e) => return Err(e),
            }
        }
        Err(self.protocol_error("respawn retry loop exited unexpectedly"))
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        if let Ok(mut handles) = self.task_handles.lock() {
            for handle in handles.drain(..) {
                handle.abort();
            }
        }
    }
}

fn child_pipe_error(name: &str, pipe: &str) -> McpError {
    McpError::Protocol {
        server: name.to_string(),
        message: format!("child did not expose {pipe}"),
    }
}

fn shutdown_error(name: &str) -> JsonRpcError {
    JsonRpcError {
        code: -32099,
        message: format!("MCP server '{name}' shutting down"),
        data: None,
    }
}

fn reset_error(name: &str) -> JsonRpcError {
    JsonRpcError {
        code: -32099,
        message: format!("MCP server '{name}' connection reset"),
        data: None,
    }
}
