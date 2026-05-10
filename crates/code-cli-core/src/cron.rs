use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tokio::sync::Mutex;

/// A scheduled task
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronTask {
    pub id: String,
    pub name: String,
    /// The prompt to execute
    pub prompt: String,
    /// Interval in seconds (0 = one-shot)
    pub interval_secs: u64,
    /// When the task was created
    pub created_at: DateTime<Utc>,
    /// When the task should next run
    pub next_run: DateTime<Utc>,
    /// When the task expires (auto-cleanup)
    pub expires_at: Option<DateTime<Utc>>,
    /// Number of times this task has run
    pub run_count: u32,
    /// Whether the task is active
    pub active: bool,
}

/// Result from a cron task execution
#[derive(Debug, Clone)]
pub struct CronResult {
    pub task_id: String,
    pub task_name: String,
    pub output: String,
    pub is_error: bool,
}

/// Runtime settings used by future cron task executions.
#[derive(Clone)]
pub struct CronRuntime {
    pub provider: Arc<dyn code_cli_provider::LlmProvider>,
    pub model: String,
    pub tool_ctx: code_cli_tools::ToolContext,
}

/// The cron scheduler manages background timed tasks
pub struct CronScheduler {
    tasks: Arc<Mutex<HashMap<String, CronTask>>>,
    runtime: Arc<RwLock<CronRuntime>>,
    /// Channel to send results back to the TUI
    result_tx: tokio::sync::mpsc::UnboundedSender<CronResult>,
}

impl CronScheduler {
    pub fn new(
        result_tx: tokio::sync::mpsc::UnboundedSender<CronResult>,
        tool_ctx: code_cli_tools::ToolContext,
        provider: Arc<dyn code_cli_provider::LlmProvider>,
        model: String,
    ) -> Self {
        Self {
            tasks: Arc::new(Mutex::new(HashMap::new())),
            runtime: Arc::new(RwLock::new(CronRuntime {
                provider,
                model,
                tool_ctx,
            })),
            result_tx,
        }
    }

    /// Clone the result sender (UnboundedSender is Clone)
    pub fn result_tx_clone(&self) -> tokio::sync::mpsc::UnboundedSender<CronResult> {
        self.result_tx.clone()
    }

    /// Add a recurring task
    pub async fn schedule(
        &self,
        name: &str,
        prompt: &str,
        interval_secs: u64,
        expires_in_hours: Option<u64>,
    ) -> String {
        let id = format!(
            "cron-{}",
            uuid::Uuid::new_v4()
                .to_string()
                .split('-')
                .next()
                .unwrap_or("0")
        );
        let now = Utc::now();
        let task = CronTask {
            id: id.clone(),
            name: name.to_string(),
            prompt: prompt.to_string(),
            interval_secs,
            created_at: now,
            next_run: now + Duration::seconds(interval_secs as i64),
            expires_at: expires_in_hours.map(|h| now + Duration::hours(h as i64)),
            run_count: 0,
            active: true,
        };
        self.tasks.lock().await.insert(id.clone(), task);
        id
    }

    /// Add a one-shot task (runs once after delay)
    pub async fn schedule_once(&self, name: &str, prompt: &str, delay_secs: u64) -> String {
        let id = format!(
            "once-{}",
            uuid::Uuid::new_v4()
                .to_string()
                .split('-')
                .next()
                .unwrap_or("0")
        );
        let now = Utc::now();
        let task = CronTask {
            id: id.clone(),
            name: name.to_string(),
            prompt: prompt.to_string(),
            interval_secs: 0, // one-shot
            created_at: now,
            next_run: now + Duration::seconds(delay_secs as i64),
            expires_at: None,
            run_count: 0,
            active: true,
        };
        self.tasks.lock().await.insert(id.clone(), task);
        id
    }

    /// Remove a task
    pub async fn remove(&self, id: &str) -> bool {
        self.tasks.lock().await.remove(id).is_some()
    }

    /// List all tasks
    pub async fn list(&self) -> Vec<CronTask> {
        self.tasks.lock().await.values().cloned().collect()
    }

    /// Get tasks handle for the tick loop
    pub fn tasks_handle(&self) -> Arc<Mutex<HashMap<String, CronTask>>> {
        self.tasks.clone()
    }

    /// Get the shared runtime handle used by the tick loop.
    pub fn runtime_handle(&self) -> Arc<RwLock<CronRuntime>> {
        self.runtime.clone()
    }

    /// Update the context used by future scheduled task runs.
    pub fn update_tool_context(&self, tool_ctx: code_cli_tools::ToolContext) {
        match self.runtime.write() {
            Ok(mut guard) => guard.tool_ctx = tool_ctx,
            Err(poisoned) => poisoned.into_inner().tool_ctx = tool_ctx,
        }
    }

    /// Update the provider and model used by future scheduled task runs.
    pub fn update_provider_model(
        &self,
        provider: Arc<dyn code_cli_provider::LlmProvider>,
        model: String,
    ) {
        match self.runtime.write() {
            Ok(mut guard) => {
                guard.provider = provider;
                guard.model = model;
            }
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                guard.provider = provider;
                guard.model = model;
            }
        }
    }

    /// Update all runtime settings used by future scheduled task runs.
    pub fn update_runtime(
        &self,
        tool_ctx: code_cli_tools::ToolContext,
        provider: Arc<dyn code_cli_provider::LlmProvider>,
        model: String,
    ) {
        match self.runtime.write() {
            Ok(mut guard) => {
                guard.tool_ctx = tool_ctx;
                guard.provider = provider;
                guard.model = model;
            }
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                guard.tool_ctx = tool_ctx;
                guard.provider = provider;
                guard.model = model;
            }
        }
    }

    /// Start the background tick loop. Call this once via tokio::spawn.
    /// The tick loop checks every 5 seconds for tasks that need to run.
    /// When a task fires, it sends the prompt to the provided callback.
    pub fn start_tick_loop(
        tasks: Arc<Mutex<HashMap<String, CronTask>>>,
        runtime: Arc<RwLock<CronRuntime>>,
        result_tx: tokio::sync::mpsc::UnboundedSender<CronResult>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;

                let now = Utc::now();
                let mut to_run: Vec<(String, String)> = Vec::new();

                {
                    let mut tasks_guard = tasks.lock().await;
                    let mut to_remove = Vec::new();
                    for (id, task) in tasks_guard.iter_mut() {
                        if !task.active {
                            continue;
                        }
                        // Check expiry
                        if let Some(expires) = task.expires_at
                            && now >= expires
                        {
                            to_remove.push(id.clone());
                            continue;
                        }
                        // Check if due
                        if now >= task.next_run {
                            to_run.push((id.clone(), task.prompt.clone()));
                            task.run_count += 1;
                            if task.interval_secs == 0 {
                                // One-shot: deactivate
                                task.active = false;
                            } else {
                                // Recurring: schedule next
                                task.next_run = now + Duration::seconds(task.interval_secs as i64);
                            }
                        }
                    }
                    for id in to_remove {
                        tasks_guard.remove(&id);
                    }
                }

                // Execute due tasks
                for (task_id, prompt) in to_run {
                    let task_name = {
                        let tasks_guard = tasks.lock().await;
                        tasks_guard
                            .get(&task_id)
                            .map(|t| t.name.clone())
                            .unwrap_or_default()
                    };

                    let runtime = read_runtime(&runtime);
                    let output = run_cron_task(
                        &prompt,
                        &runtime.provider,
                        &runtime.model,
                        &runtime.tool_ctx,
                    )
                    .await;
                    let is_error = output.starts_with("[Error");
                    let _ = result_tx.send(CronResult {
                        task_id,
                        task_name,
                        output,
                        is_error,
                    });
                }
            }
        })
    }
}

/// Run a cron task using a minimal turn loop
async fn run_cron_task(
    prompt: &str,
    provider: &Arc<dyn code_cli_provider::LlmProvider>,
    model: &str,
    base_tool_ctx: &code_cli_tools::ToolContext,
) -> String {
    use code_cli_tools::ToolRegistry;
    use code_cli_tools::bash::BashTool;
    use code_cli_tools::file_read::FileReadTool;
    use code_cli_tools::glob::GlobTool;
    use code_cli_tools::grep::GrepTool;

    let mut registry = ToolRegistry::new();
    registry.register(BashTool);
    registry.register(FileReadTool);
    registry.register(GrepTool);
    registry.register(GlobTool);

    let registry = Arc::new(registry);
    let tool_ctx = cron_tool_context(base_tool_ctx);

    let system_prompt = format!(
        "You are a scheduled task agent. Execute the task concisely.\nWorking directory: {}",
        tool_ctx.cwd.display()
    );

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let mut messages = vec![code_cli_provider::ApiMessage {
        role: code_cli_provider::Role::User,
        content: vec![code_cli_provider::ContentBlock::Text {
            text: prompt.to_string(),
        }],
    }];

    let hooks = Arc::new(crate::hooks::HookManager::default());

    let result = crate::query::run_turn_loop(crate::query::TurnParams {
        messages: &mut messages,
        system_prompt: &system_prompt,
        provider: provider.clone(),
        registry,
        tool_ctx: &tool_ctx,
        model,
        event_tx: tx,
        cancel,
        hooks,
        permission_tx: None,
        ask_user_tx: None,
    })
    .await;

    rx.close();
    let mut output = String::new();
    while let Some(event) = rx.recv().await {
        if let crate::query::TurnEvent::TextDelta(text) = event {
            output.push_str(&text);
        }
    }

    if let Err(e) = result {
        return format!("[Error: {}]", e);
    }
    if output.is_empty() {
        "Task completed.".to_string()
    } else if output.len() > 5000 {
        // Safe truncation at char boundary
        let mut end = 5000;
        while !output.is_char_boundary(end) && end > 0 {
            end -= 1;
        }
        output.truncate(end);
        output.push_str("\n[Truncated]");
        output
    } else {
        output
    }
}

fn read_runtime(runtime: &Arc<RwLock<CronRuntime>>) -> CronRuntime {
    match runtime.read() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn cron_tool_context(base_tool_ctx: &code_cli_tools::ToolContext) -> code_cli_tools::ToolContext {
    let mut tool_ctx = base_tool_ctx.clone();
    tool_ctx.session_id = format!("cron-{}", uuid::Uuid::new_v4());
    tool_ctx
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use futures::stream;

    struct TestProvider {
        name: String,
    }

    #[async_trait]
    impl code_cli_provider::LlmProvider for TestProvider {
        fn name(&self) -> &str {
            &self.name
        }

        async fn stream_completion(
            &self,
            _req: code_cli_provider::CompletionRequest,
        ) -> Result<code_cli_provider::StreamResult, code_cli_provider::ProviderError> {
            Ok(Box::pin(stream::empty()))
        }

        fn context_window(&self, _model: &str) -> u32 {
            100_000
        }

        fn max_output_tokens(&self, _model: &str) -> u32 {
            4_000
        }
    }

    fn test_provider(name: &str) -> Arc<dyn code_cli_provider::LlmProvider> {
        Arc::new(TestProvider {
            name: name.to_string(),
        })
    }

    #[test]
    fn cron_tool_context_inherits_permission_settings() {
        let base = code_cli_tools::ToolContext {
            cwd: std::path::PathBuf::from("/workspace"),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::AcceptEdits,
            session_allowed: vec!["Read".to_string()],
            disabled_tools: vec!["Bash".to_string()],
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };

        let inherited = cron_tool_context(&base);

        assert_eq!(inherited.cwd, base.cwd);
        assert!(inherited.session_id.starts_with("cron-"));
        assert_eq!(
            inherited.permission_mode,
            code_cli_tools::PermissionMode::AcceptEdits
        );
        assert_eq!(inherited.session_allowed, vec!["Read"]);
        assert_eq!(inherited.disabled_tools, vec!["Bash"]);
    }

    #[test]
    fn update_tool_context_replaces_future_context() {
        let base = code_cli_tools::ToolContext {
            cwd: std::path::PathBuf::from("/workspace"),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::Default,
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
        let scheduler = CronScheduler::new(
            tokio::sync::mpsc::unbounded_channel().0,
            base,
            test_provider("old"),
            "old-model".to_string(),
        );
        let updated = code_cli_tools::ToolContext {
            cwd: std::path::PathBuf::from("/workspace"),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::Plan,
            session_allowed: Vec::new(),
            disabled_tools: vec!["Bash".to_string()],
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };

        scheduler.update_tool_context(updated.clone());
        let read = read_runtime(&scheduler.runtime_handle());

        assert_eq!(
            read.tool_ctx.permission_mode,
            code_cli_tools::PermissionMode::Plan
        );
        assert_eq!(read.tool_ctx.disabled_tools, updated.disabled_tools);
        assert_eq!(read.provider.name(), "old");
        assert_eq!(read.model, "old-model");
    }

    #[test]
    fn update_runtime_replaces_provider_model_and_context() {
        let base = code_cli_tools::ToolContext {
            cwd: std::path::PathBuf::from("/workspace"),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::Default,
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
        let scheduler = CronScheduler::new(
            tokio::sync::mpsc::unbounded_channel().0,
            base,
            test_provider("old"),
            "old-model".to_string(),
        );
        let updated = code_cli_tools::ToolContext {
            cwd: std::path::PathBuf::from("/workspace"),
            session_id: "parent".to_string(),
            permission_mode: code_cli_tools::PermissionMode::AcceptEdits,
            session_allowed: vec!["Read".to_string()],
            disabled_tools: vec!["Bash".to_string()],
            allowed_tools: None,
            read_files: Vec::new(),
            turn_id: None,
            approval_mode: code_cli_tools::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        };

        scheduler.update_runtime(
            updated.clone(),
            test_provider("new"),
            "new-model".to_string(),
        );
        let read = read_runtime(&scheduler.runtime_handle());

        assert_eq!(
            read.tool_ctx.permission_mode,
            code_cli_tools::PermissionMode::AcceptEdits
        );
        assert_eq!(read.tool_ctx.session_allowed, updated.session_allowed);
        assert_eq!(read.tool_ctx.disabled_tools, updated.disabled_tools);
        assert_eq!(read.provider.name(), "new");
        assert_eq!(read.model, "new-model");
    }
}
