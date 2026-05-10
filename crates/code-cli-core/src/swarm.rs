use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Mutex;

use code_cli_provider::{ApiMessage, ContentBlock, LlmProvider, Role};

use crate::compaction::truncate_utf8;
use code_cli_tools::{
    PermissionMode, PermissionTx, ToolContext, ToolRegistry, bash::BashTool,
    file_edit::FileEditTool, file_read::FileReadTool, file_write::FileWriteTool, glob::GlobTool,
    grep::GrepTool,
};

use crate::query::{TurnEvent, TurnParams, run_turn_loop};

// === Task types ===

/// A task in the swarm's work queue.
#[derive(Debug, Clone)]
pub struct SwarmTask {
    pub id: String,
    pub description: String,
    pub display_name: String,
    pub status: TaskStatus,
    pub result: Option<String>,
    pub assigned_to: Option<String>,
}

impl SwarmTask {
    fn display_name(&self) -> &str {
        if self.display_name.trim().is_empty() {
            &self.description
        } else {
            &self.display_name
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwarmProgressStatus {
    Started,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwarmProgressEvent {
    pub agent_id: String,
    pub task_id: String,
    pub task_label: String,
    pub status: SwarmProgressStatus,
    pub preview: Option<String>,
}

impl SwarmProgressEvent {
    pub fn started(agent_id: &str, task_id: &str, task_label: &str) -> Self {
        Self {
            agent_id: agent_id.to_string(),
            task_id: task_id.to_string(),
            task_label: task_label.to_string(),
            status: SwarmProgressStatus::Started,
            preview: None,
        }
    }

    pub fn completed(agent_id: &str, task_id: &str, task_label: &str, preview: String) -> Self {
        Self {
            agent_id: agent_id.to_string(),
            task_id: task_id.to_string(),
            task_label: task_label.to_string(),
            status: SwarmProgressStatus::Completed,
            preview: Some(preview),
        }
    }

    pub fn failed(agent_id: &str, task_id: &str, task_label: &str, error: String) -> Self {
        Self {
            agent_id: agent_id.to_string(),
            task_id: task_id.to_string(),
            task_label: task_label.to_string(),
            status: SwarmProgressStatus::Failed,
            preview: Some(error),
        }
    }

    pub fn display_message(&self) -> String {
        match self.status {
            SwarmProgressStatus::Started => {
                format!("[{}] Starting: {}", self.agent_id, self.task_label)
            }
            SwarmProgressStatus::Completed => format!(
                "[{}] Completed: {} -> {}",
                self.agent_id,
                self.task_label,
                self.preview.as_deref().unwrap_or_default()
            ),
            SwarmProgressStatus::Failed => format!(
                "[{}] Failed: {} -> {}",
                self.agent_id,
                self.task_label,
                self.preview.as_deref().unwrap_or_default()
            ),
        }
    }
}

// === TaskList ===

/// Shared task list for all swarm agents.
#[derive(Debug, Default, Clone)]
pub struct TaskList {
    pub tasks: Vec<SwarmTask>,
}

impl TaskList {
    pub fn new(tasks: Vec<String>) -> Self {
        Self::new_with_display_names(tasks, Vec::new())
    }

    pub fn new_with_display_names(tasks: Vec<String>, display_names: Vec<String>) -> Self {
        Self {
            tasks: tasks
                .into_iter()
                .enumerate()
                .map(|(i, desc)| SwarmTask {
                    id: format!("task-{}", i + 1),
                    display_name: display_names
                        .get(i)
                        .filter(|name| !name.trim().is_empty())
                        .cloned()
                        .unwrap_or_else(|| desc.clone()),
                    description: desc,
                    status: TaskStatus::Pending,
                    result: None,
                    assigned_to: None,
                })
                .collect(),
        }
    }

    /// Claim the next pending task, returning (id, description, display name) if one exists.
    pub fn claim_next(&mut self, agent_id: &str) -> Option<(String, String, String)> {
        let idx = self
            .tasks
            .iter()
            .position(|t| t.status == TaskStatus::Pending)?;
        self.tasks[idx].status = TaskStatus::InProgress;
        self.tasks[idx].assigned_to = Some(agent_id.to_string());
        Some((
            self.tasks[idx].id.clone(),
            self.tasks[idx].description.clone(),
            self.tasks[idx].display_name().to_string(),
        ))
    }

    /// Mark a task as completed with its result.
    pub fn complete(&mut self, task_id: &str, result: String) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            task.status = TaskStatus::Completed;
            task.result = Some(result);
        }
    }

    /// Mark a task as failed with an error message.
    pub fn fail(&mut self, task_id: &str, error: String) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            task.status = TaskStatus::Failed;
            task.result = Some(error);
        }
    }

    /// Check if all tasks are done (completed or failed).
    pub fn all_done(&self) -> bool {
        self.tasks
            .iter()
            .all(|t| matches!(t.status, TaskStatus::Completed | TaskStatus::Failed))
    }

    /// Get a summary of task statuses.
    pub fn summary(&self) -> String {
        let total = self.tasks.len();
        let completed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();
        let failed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count();
        let in_progress = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::InProgress)
            .count();
        let pending = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Pending)
            .count();
        format!(
            "Tasks: {}/{} completed, {} failed, {} in progress, {} pending",
            completed, total, failed, in_progress, pending
        )
    }

    /// Get results of all completed tasks as a formatted string.
    pub fn completed_results(&self) -> String {
        let completed: Vec<&SwarmTask> = self.completed_tasks();
        if completed.is_empty() {
            return "No tasks completed.".to_string();
        }
        completed
            .iter()
            .map(|t| {
                format!(
                    "[{}] {}\n{}",
                    t.id,
                    t.display_name(),
                    t.result.as_deref().unwrap_or("(no output)")
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn completed_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count()
    }

    pub fn failed_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count()
    }

    pub fn all_results(&self) -> String {
        let done: Vec<&SwarmTask> = self
            .tasks
            .iter()
            .filter(|t| matches!(t.status, TaskStatus::Completed | TaskStatus::Failed))
            .collect();
        if done.is_empty() {
            return "No tasks completed.".to_string();
        }
        done.iter()
            .map(|t| {
                let status = match t.status {
                    TaskStatus::Completed => "completed",
                    TaskStatus::Failed => "failed",
                    TaskStatus::Pending => "pending",
                    TaskStatus::InProgress => "in progress",
                };
                format!(
                    "[{}] {} ({})\n{}",
                    t.id,
                    t.display_name(),
                    status,
                    t.result.as_deref().unwrap_or("(no output)")
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn completed_tasks(&self) -> Vec<&SwarmTask> {
        self.tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .collect()
    }
}

// === SwarmConfig ===

/// Swarm configuration.
#[derive(Clone)]
pub struct SwarmConfig {
    pub max_concurrent: usize,
    /// Model override; empty string means use the caller's model.
    pub model: String,
    /// Use only local read/search tools and force permission mode to Plan.
    pub read_only: bool,
    /// Permission mode override for every spawned agent.
    pub permission_mode_override: Option<PermissionMode>,
    /// Optional display labels for tasks. These are used in UI progress and
    /// result summaries only; agents still receive the full task prompt.
    pub task_display_names: Vec<String>,
}

impl Default for SwarmConfig {
    fn default() -> Self {
        Self {
            max_concurrent: 3,
            model: String::new(),
            read_only: false,
            permission_mode_override: None,
            task_display_names: Vec::new(),
        }
    }
}

pub struct SwarmRuntime {
    pub cancel: Arc<AtomicBool>,
    pub permission_tx: Option<PermissionTx>,
    pub progress_tx: tokio::sync::mpsc::UnboundedSender<SwarmProgressEvent>,
}

struct AgentTaskEnv {
    provider: Arc<dyn LlmProvider>,
    model: String,
    cwd: std::path::PathBuf,
    base_tool_ctx: ToolContext,
    config: SwarmConfig,
    cancel: Arc<AtomicBool>,
    permission_tx: Option<PermissionTx>,
}

// === run_swarm ===

/// Run a swarm: distribute tasks across concurrent sub-agents.
///
/// Each agent claims tasks from the shared list, executes them via a turn loop,
/// and reports results back. Agents keep claiming tasks until the list is exhausted.
pub async fn run_swarm(
    tasks: Vec<String>,
    provider: Arc<dyn LlmProvider>,
    model: &str,
    cwd: &std::path::Path,
    config: SwarmConfig,
    tool_ctx: ToolContext,
    runtime: SwarmRuntime,
) -> Result<TaskList> {
    let task_list = Arc::new(Mutex::new(TaskList::new_with_display_names(
        tasks,
        config.task_display_names.clone(),
    )));
    let max_agents = config.max_concurrent;
    let effective_model = if config.model.is_empty() {
        model.to_string()
    } else {
        config.model.clone()
    };

    let mut handles = Vec::new();

    for agent_idx in 0..max_agents {
        let agent_id = format!("agent-{}", agent_idx + 1);
        let task_list = task_list.clone();
        let progress_tx = runtime.progress_tx.clone();
        let env = AgentTaskEnv {
            provider: provider.clone(),
            model: effective_model.clone(),
            cwd: cwd.to_path_buf(),
            base_tool_ctx: tool_ctx.clone(),
            config: config.clone(),
            cancel: runtime.cancel.clone(),
            permission_tx: runtime.permission_tx.clone(),
        };

        handles.push(tokio::spawn(async move {
            loop {
                if env.cancel.load(Ordering::Relaxed) {
                    break;
                }

                // Claim the next pending task.
                let task_info = {
                    let mut list = task_list.lock().await;
                    list.claim_next(&agent_id)
                };

                let (task_id, task_desc, task_display_name) = match task_info {
                    Some(info) => info,
                    None => break, // No more tasks; agent exits.
                };

                let _ = progress_tx.send(SwarmProgressEvent::started(
                    &agent_id,
                    &task_id,
                    &task_display_name,
                ));

                let result = run_agent_task(&task_desc, &env).await;

                let mut list = task_list.lock().await;
                match result {
                    Ok(output) => {
                        let preview = truncate_utf8(&output, 100);
                        let _ = progress_tx.send(SwarmProgressEvent::completed(
                            &agent_id,
                            &task_id,
                            &task_display_name,
                            preview,
                        ));
                        list.complete(&task_id, output);
                    }
                    Err(e) => {
                        let error = e.to_string();
                        let _ = progress_tx.send(SwarmProgressEvent::failed(
                            &agent_id,
                            &task_id,
                            &task_display_name,
                            error.clone(),
                        ));
                        list.fail(&task_id, error);
                    }
                }
            }
        }));
    }

    for handle in handles {
        // Ignore JoinError. Agent panics are captured in the task result.
        let _ = handle.await;
    }

    let list = task_list.lock().await;
    Ok(list.clone())
}

// === run_agent_task ===

/// Run a single task using a fresh turn loop (no AgentTool to avoid recursion).
async fn run_agent_task(task: &str, env: &AgentTaskEnv) -> Result<String> {
    let registry = build_agent_registry(env.config.read_only);
    let registry = Arc::new(registry);
    let mut tool_ctx = agent_tool_context(
        &env.base_tool_ctx,
        &env.cwd,
        env.config.permission_mode_override,
    );
    tool_ctx.permission_tx = env.permission_tx.clone();

    let mode_note = if env.config.read_only {
        "You are in read-only planning mode. Do not call shell or editing tools; use only local read/search tools."
    } else {
        "You may use the available tools according to the caller's permission mode."
    };

    let system_prompt = format!(
        "You are a swarm agent of code-cli. Complete the assigned task concisely and thoroughly.\n\
         Working directory: {}\n\
         {}\n\
         Report your findings clearly.",
        env.cwd.display(),
        mode_note
    );

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    let mut messages = vec![ApiMessage {
        role: Role::User,
        content: vec![ContentBlock::Text {
            text: task.to_string(),
        }],
    }];

    let result = run_turn_loop(TurnParams {
        messages: &mut messages,
        system_prompt: &system_prompt,
        provider: env.provider.clone(),
        registry,
        tool_ctx: &tool_ctx,
        model: &env.model,
        event_tx: tx,
        cancel: env.cancel.clone(),
        hooks: Arc::new(crate::hooks::HookManager::default()),
        permission_tx: env.permission_tx.clone(),
        ask_user_tx: None,
    })
    .await;

    // Drain the channel after the loop completes.
    rx.close();
    let mut output = String::new();
    while let Some(event) = rx.recv().await {
        match event {
            TurnEvent::TextDelta(text) => output.push_str(&text),
            TurnEvent::Error(msg) => output.push_str(&format!("[Error: {msg}]\n")),
            _ => {}
        }
    }

    result?;

    if env.cancel.load(Ordering::Relaxed) {
        anyhow::bail!("Background agent task cancelled by user.");
    }

    if output.is_empty() {
        return Ok("Task completed with no text output.".to_string());
    }

    if output.len() > 50_000 {
        output = truncate_utf8(&output, 50_000);
    }

    Ok(output)
}

fn build_agent_registry(read_only: bool) -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    registry.register(FileReadTool);
    registry.register(GrepTool);
    registry.register(GlobTool);
    if read_only {
        return registry;
    }
    registry.register(BashTool);
    registry.register(FileWriteTool);
    registry.register(FileEditTool);
    registry
}

fn agent_tool_context(
    base_tool_ctx: &ToolContext,
    cwd: &std::path::Path,
    permission_mode_override: Option<PermissionMode>,
) -> ToolContext {
    let mut tool_ctx = base_tool_ctx.clone();
    tool_ctx.cwd = cwd.to_path_buf();
    if let Some(permission_mode) = permission_mode_override {
        tool_ctx.permission_mode = permission_mode;
    }
    let session_id = format!("swarm-{}", uuid::Uuid::new_v4());
    // Stamp a fresh turn_id per agent so /checkpoints surfaces each
    // swarm task as a distinct group instead of rolling them all under
    // the parent turn (which would hide the parallel structure and let
    // `/undo-turn` accidentally revert one task's worth of edits while
    // leaving its siblings).
    tool_ctx.turn_id = Some(session_id.clone());
    tool_ctx.session_id = session_id;
    tool_ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_list_uses_display_names_for_user_facing_results() {
        let mut list = TaskList::new_with_display_names(
            vec![
                "full hidden prompt one".to_string(),
                "full hidden prompt two".to_string(),
            ],
            vec!["Correctness".to_string(), "Risk".to_string()],
        );

        let claimed = list.claim_next("agent-1").expect("claim");
        assert_eq!(claimed.1, "full hidden prompt one");
        assert_eq!(claimed.2, "Correctness");
        list.complete("task-1", "plan output".to_string());

        let results = list.all_results();
        assert!(results.contains("[task-1] Correctness (completed)"));
        assert!(results.contains("plan output"));
        assert!(!results.contains("full hidden prompt one"));
    }

    #[test]
    fn swarm_progress_event_keeps_structured_fields_and_legacy_message() {
        let event = SwarmProgressEvent::completed(
            "agent-2",
            "task-3",
            "Risk and rollback",
            "checked rollback path".to_string(),
        );

        assert_eq!(event.agent_id, "agent-2");
        assert_eq!(event.task_id, "task-3");
        assert_eq!(event.task_label, "Risk and rollback");
        assert_eq!(event.status, SwarmProgressStatus::Completed);
        assert_eq!(
            event.display_message(),
            "[agent-2] Completed: Risk and rollback -> checked rollback path"
        );
    }

    #[test]
    fn agent_tool_context_inherits_permission_settings() {
        let cwd = std::path::PathBuf::from("/workspace");
        let base = ToolContext {
            cwd: cwd.clone(),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::Plan,
            session_allowed: vec!["Read".to_string()],
            disabled_tools: vec!["Bash".to_string()],
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: Some("parent-turn".to_string()),
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };

        let inherited = agent_tool_context(&base, &cwd, None);

        assert_eq!(inherited.cwd, cwd);
        assert!(inherited.session_id.starts_with("swarm-"));
        assert_eq!(
            inherited.permission_mode,
            code_cli_tools::PermissionMode::Plan
        );
        assert_eq!(inherited.session_allowed, vec!["Read"]);
        assert_eq!(inherited.disabled_tools, vec!["Bash"]);
        // Each swarm agent gets its own turn_id so /checkpoints groups it
        // separately from the parent submission and from sibling agents.
        assert_ne!(inherited.turn_id, base.turn_id);
        assert_eq!(
            inherited.turn_id.as_deref(),
            Some(inherited.session_id.as_str())
        );
    }

    #[test]
    fn agent_tool_context_can_force_plan_mode() {
        let cwd = std::path::PathBuf::from("/workspace");
        let base = ToolContext {
            cwd: cwd.clone(),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::Bypass,
            session_allowed: Vec::new(),
            disabled_tools: Vec::new(),
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };

        let inherited = agent_tool_context(&base, &cwd, Some(code_cli_tools::PermissionMode::Plan));

        assert_eq!(
            inherited.permission_mode,
            code_cli_tools::PermissionMode::Plan
        );
    }

    #[test]
    fn read_only_registry_excludes_mutating_tools() {
        let registry = build_agent_registry(true);

        assert!(registry.find("Read").is_some());
        assert!(registry.find("Grep").is_some());
        assert!(registry.find("Glob").is_some());
        assert!(registry.find("Bash").is_none());
        assert!(registry.find("Write").is_none());
        assert!(registry.find("Edit").is_none());
    }
}
