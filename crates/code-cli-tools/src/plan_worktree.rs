//! Plan mode and Git worktree isolation tools.
//!
//! - EnterPlanMode: Switch to read-only plan mode
//! - ExitPlanMode: Restore previous permission mode
//! - EnterWorktree: Create isolated git worktree
//! - ExitWorktree: Leave worktree (keep or remove)

use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::traits::{PermissionMode, Tool, ToolContext, ToolContextUpdate, ToolResult};

// ── Shared State ─────────────────────────────────────────

/// Tracks the pre-plan permission mode and worktree session.
#[derive(Debug)]
pub struct PlanWorktreeState {
    inner: Arc<Mutex<PlanWorktreeInner>>,
}

#[derive(Debug, Default)]
struct PlanWorktreeInner {
    /// Permission mode before entering plan mode (to restore on exit)
    pre_plan_mode: Option<PermissionMode>,
    /// Active worktree session
    worktree: Option<WorktreeSession>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct WorktreeSession {
    original_cwd: PathBuf,
    worktree_path: PathBuf,
    worktree_branch: String,
    session_id: String,
}

impl Default for PlanWorktreeState {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(PlanWorktreeInner::default())),
        }
    }
}

impl PlanWorktreeState {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Clone for PlanWorktreeState {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

// ── EnterPlanMode ────────────────────────────────────────

pub struct EnterPlanModeTool {
    state: PlanWorktreeState,
}

impl EnterPlanModeTool {
    pub fn new(state: PlanWorktreeState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl Tool for EnterPlanModeTool {
    fn name(&self) -> &str {
        "EnterPlanMode"
    }

    fn description(&self) -> &str {
        "Enter plan mode. In plan mode, only read-only tools are allowed. Use this to safely explore and plan before making changes."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    async fn call(&self, _input: Value, ctx: &ToolContext) -> ToolResult {
        if ctx.permission_mode == PermissionMode::Plan {
            return ToolResult::text("Already in plan mode.");
        }

        // Save current mode before switching
        {
            let mut inner = self.state.inner.lock().await;
            inner.pre_plan_mode = Some(ctx.permission_mode);
        }

        ToolResult::text(
            "Entered plan mode. Only read-only tools (Read, Glob, Grep, LSP) are available.\n\
             Use ExitPlanMode when ready to make changes.",
        )
        .with_context_update(ToolContextUpdate {
            permission_mode: Some(PermissionMode::Plan),
            ..Default::default()
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }
}

// ── ExitPlanMode ─────────────────────────────────────────

pub struct ExitPlanModeTool {
    state: PlanWorktreeState,
}

impl ExitPlanModeTool {
    pub fn new(state: PlanWorktreeState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl Tool for ExitPlanModeTool {
    fn name(&self) -> &str {
        "ExitPlanMode"
    }

    fn description(&self) -> &str {
        "Exit plan mode and restore the previous permission mode."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    async fn call(&self, _input: Value, ctx: &ToolContext) -> ToolResult {
        if ctx.permission_mode != PermissionMode::Plan {
            return ToolResult::text("Not currently in plan mode.");
        }

        let restored_mode = {
            let mut inner = self.state.inner.lock().await;
            inner
                .pre_plan_mode
                .take()
                .unwrap_or(PermissionMode::Default)
        };

        ToolResult::text(format!(
            "Exited plan mode. Permission mode restored to '{}'.",
            restored_mode
        ))
        .with_context_update(ToolContextUpdate {
            permission_mode: Some(restored_mode),
            ..Default::default()
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }
}

// ── EnterWorktree ────────────────────────────────────────

pub struct EnterWorktreeTool {
    state: PlanWorktreeState,
}

impl EnterWorktreeTool {
    pub fn new(state: PlanWorktreeState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl Tool for EnterWorktreeTool {
    fn name(&self) -> &str {
        "EnterWorktree"
    }

    fn description(&self) -> &str {
        "Create an isolated git worktree for safe code changes. Changes in the worktree don't affect the main branch until merged."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Optional worktree name (letters, digits, dashes, underscores). Auto-generated if not provided."
                }
            }
        })
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> ToolResult {
        // Check if already in a worktree
        {
            let inner = self.state.inner.lock().await;
            if inner.worktree.is_some() {
                return ToolResult::error(
                    "Already in a worktree. Exit the current worktree first.",
                );
            }
        }

        // Validate we're in a git repo
        let git_root = match find_git_root(&ctx.cwd).await {
            Some(root) => root,
            None => return ToolResult::error("Not in a git repository."),
        };

        // Generate or validate name
        let name = input
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                let suffix: String = ctx.session_id.chars().take(8).collect();
                if suffix.is_empty() {
                    "code-cli-worktree".to_string()
                } else {
                    format!("code-cli-{}", suffix)
                }
            });

        if !is_valid_worktree_name(&name) {
            return ToolResult::error(
                "Invalid worktree name. Use letters, digits, dashes, underscores only.",
            );
        }

        let branch_name = format!("worktree/{}", name);
        let worktree_path = git_root.join(".worktrees").join(&name);

        // Get current branch for base
        let base_branch = get_current_branch(&git_root)
            .await
            .unwrap_or_else(|| "HEAD".to_string());

        // Create worktree: git worktree add -B <branch> <path> <base>
        let output = tokio::process::Command::new("git")
            .args([
                "worktree",
                "add",
                "-B",
                &branch_name,
                &worktree_path.to_string_lossy(),
                &base_branch,
            ])
            .current_dir(&git_root)
            .output()
            .await;

        match output {
            Ok(out) if out.status.success() => {
                let session = WorktreeSession {
                    original_cwd: ctx.cwd.clone(),
                    worktree_path: worktree_path.clone(),
                    worktree_branch: branch_name.clone(),
                    session_id: ctx.session_id.clone(),
                };

                {
                    let mut inner = self.state.inner.lock().await;
                    inner.worktree = Some(session);
                }

                ToolResult::text(format!(
                    "Worktree created successfully.\n\
                     Path: {}\n\
                     Branch: {}\n\
                     Base: {}\n\n\
                     You are now working in an isolated copy. Use ExitWorktree when done.",
                    worktree_path.display(),
                    branch_name,
                    base_branch
                ))
                .with_context_update(ToolContextUpdate {
                    cwd: Some(worktree_path),
                    ..Default::default()
                })
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                ToolResult::error(format!("Failed to create worktree: {}", stderr.trim()))
            }
            Err(e) => ToolResult::error(format!("Failed to run git: {}", e)),
        }
    }
}

// ── ExitWorktree ─────────────────────────────────────────

pub struct ExitWorktreeTool {
    state: PlanWorktreeState,
}

impl ExitWorktreeTool {
    pub fn new(state: PlanWorktreeState) -> Self {
        Self { state }
    }
}

#[async_trait]
impl Tool for ExitWorktreeTool {
    fn name(&self) -> &str {
        "ExitWorktree"
    }

    fn description(&self) -> &str {
        "Exit the current git worktree. Choose 'keep' to preserve the branch or 'remove' to clean up."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["action"],
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["keep", "remove"],
                    "description": "'keep' preserves the worktree branch, 'remove' deletes it"
                },
                "discard_changes": {
                    "type": "boolean",
                    "description": "Required true when removing a worktree with uncommitted changes"
                }
            }
        })
    }

    async fn call(&self, input: Value, _ctx: &ToolContext) -> ToolResult {
        let action = match input.get("action").and_then(|v| v.as_str()) {
            Some(a) => a,
            None => return ToolResult::error("Missing required 'action' parameter"),
        };

        let session = {
            let inner = self.state.inner.lock().await;
            match &inner.worktree {
                Some(s) => s.clone(),
                None => return ToolResult::error("Not currently in a worktree."),
            }
        };

        match action {
            "keep" => {
                // Just clear the session state, keep the worktree on disk
                {
                    let mut inner = self.state.inner.lock().await;
                    inner.worktree = None;
                }
                ToolResult::text(format!(
                    "Exited worktree (kept).\n\
                     Branch '{}' preserved at: {}\n\
                     Restored to: {}",
                    session.worktree_branch,
                    session.worktree_path.display(),
                    session.original_cwd.display()
                ))
                .with_context_update(ToolContextUpdate {
                    cwd: Some(session.original_cwd),
                    ..Default::default()
                })
            }
            "remove" => {
                let discard = input
                    .get("discard_changes")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                // Check for uncommitted changes
                let status = tokio::process::Command::new("git")
                    .args(["status", "--porcelain"])
                    .current_dir(&session.worktree_path)
                    .output()
                    .await;

                if let Ok(out) = &status {
                    let changes = String::from_utf8_lossy(&out.stdout);
                    let change_count = changes.lines().filter(|l| !l.is_empty()).count();
                    if change_count > 0 && !discard {
                        return ToolResult::error(format!(
                            "Worktree has {} uncommitted change(s). Set discard_changes=true to force removal, or commit your changes first.",
                            change_count
                        ));
                    }
                }

                // Remove worktree: git worktree remove --force <path>
                let remove_result = tokio::process::Command::new("git")
                    .args([
                        "worktree",
                        "remove",
                        "--force",
                        &session.worktree_path.to_string_lossy(),
                    ])
                    .current_dir(&session.original_cwd)
                    .output()
                    .await;

                match remove_result {
                    Ok(out) if out.status.success() => {
                        let branch_result = tokio::process::Command::new("git")
                            .args(["branch", "-D", &session.worktree_branch])
                            .current_dir(&session.original_cwd)
                            .output()
                            .await;

                        {
                            let mut inner = self.state.inner.lock().await;
                            inner.worktree = None;
                        }

                        match branch_result {
                            Ok(branch_out) if branch_out.status.success() => ToolResult::text(
                                format!(
                                    "Worktree removed.\n\
                                         Cleaned up: {} (branch '{}')\n\
                                         Restored to: {}",
                                    session.worktree_path.display(),
                                    session.worktree_branch,
                                    session.original_cwd.display()
                                ),
                            )
                            .with_context_update(ToolContextUpdate {
                                cwd: Some(session.original_cwd),
                                ..Default::default()
                            }),
                            Ok(branch_out) => {
                                let stderr = String::from_utf8_lossy(&branch_out.stderr);
                                ToolResult::text(format!(
                                    "Worktree removed, but branch cleanup failed: {}\nRestored to: {}",
                                    stderr.trim(),
                                    session.original_cwd.display()
                                ))
                                .with_context_update(ToolContextUpdate {
                                    cwd: Some(session.original_cwd),
                                    ..Default::default()
                                })
                            }
                            Err(e) => ToolResult::text(format!(
                                "Worktree removed, but branch cleanup failed: {}\nRestored to: {}",
                                e,
                                session.original_cwd.display()
                            ))
                            .with_context_update(ToolContextUpdate {
                                cwd: Some(session.original_cwd),
                                ..Default::default()
                            }),
                        }
                    }
                    Ok(out) => {
                        let stderr = String::from_utf8_lossy(&out.stderr);
                        ToolResult::error(format!("Failed to remove worktree: {}", stderr.trim()))
                    }
                    Err(e) => ToolResult::error(format!("Failed to remove worktree: {}", e)),
                }
            }
            _ => ToolResult::error("action must be 'keep' or 'remove'"),
        }
    }
}

// ── Helpers ──────────────────────────────────────────────

fn is_valid_worktree_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == '.')
}

async fn find_git_root(cwd: &std::path::Path) -> Option<PathBuf> {
    let output = tokio::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
        .await
        .ok()?;

    if output.status.success() {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Some(PathBuf::from(path))
    } else {
        None
    }
}

async fn get_current_branch(git_root: &std::path::Path) -> Option<String> {
    let output = tokio::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(git_root)
        .output()
        .await
        .ok()?;

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}
