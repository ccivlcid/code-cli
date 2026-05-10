//! Model-callable Task* tools.
//!
//! Each tool is a thin async wrapper that translates the JSON arg shape
//! into a `TaskStore` call and renders the result back as `ToolResult`.
//! All four are concurrency-safe; `TaskGet` and `TaskList` are also
//! read-only.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::HashMap;

use crate::traits::{Tool, ToolContext, ToolResult};

use super::store::TaskStore;
use super::types::{TaskStatus, TaskUpdates};

// ── TaskCreate Tool ──────────────────────────────────────

pub struct TaskCreateTool {
    store: TaskStore,
}

impl TaskCreateTool {
    pub fn new(store: TaskStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TaskCreateTool {
    fn name(&self) -> &str {
        "TaskCreate"
    }

    fn description(&self) -> &str {
        "Create a new task to track work. Tasks help organize complex multi-step work and coordinate between agents."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["subject", "description"],
            "properties": {
                "subject": {
                    "type": "string",
                    "description": "A brief, actionable title in imperative form (e.g., 'Fix authentication bug')"
                },
                "description": {
                    "type": "string",
                    "description": "What needs to be done"
                },
                "activeForm": {
                    "type": "string",
                    "description": "Present continuous form shown in spinner when in_progress (e.g., 'Fixing authentication bug')"
                },
                "metadata": {
                    "type": "object",
                    "description": "Arbitrary metadata to attach to the task"
                }
            }
        })
    }

    async fn call(&self, input: Value, _ctx: &ToolContext) -> ToolResult {
        let subject = match input.get("subject").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => return ToolResult::error("Missing required 'subject' parameter"),
        };
        let description = match input.get("description").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => return ToolResult::error("Missing required 'description' parameter"),
        };
        let active_form = input
            .get("activeForm")
            .and_then(|v| v.as_str())
            .map(String::from);
        let metadata = input
            .get("metadata")
            .and_then(|v| serde_json::from_value::<HashMap<String, Value>>(v.clone()).ok());

        match self
            .store
            .create(subject, description, active_form, metadata)
            .await
        {
            Ok(task) => ToolResult::text(format!(
                "Task #{} created successfully: {}",
                task.id, task.subject
            )),
            Err(e) => ToolResult::error(format!("Failed to create task: {}", e)),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
}

// ── TaskGet Tool ─────────────────────────────────────────

pub struct TaskGetTool {
    store: TaskStore,
}

impl TaskGetTool {
    pub fn new(store: TaskStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TaskGetTool {
    fn name(&self) -> &str {
        "TaskGet"
    }

    fn description(&self) -> &str {
        "Get details of a specific task by its ID."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["taskId"],
            "properties": {
                "taskId": {
                    "type": "string",
                    "description": "The ID of the task to retrieve"
                }
            }
        })
    }

    async fn call(&self, input: Value, _ctx: &ToolContext) -> ToolResult {
        let id = match input.get("taskId").and_then(|v| v.as_str()) {
            Some(s) => s,
            None => return ToolResult::error("Missing required 'taskId' parameter"),
        };

        match self.store.get(id).await {
            Some(task) => {
                let json = serde_json::to_string_pretty(&task).unwrap_or_default();
                ToolResult::text(json)
            }
            None => ToolResult::error(format!("Task {} not found", id)),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
    fn is_read_only(&self) -> bool {
        true
    }
}

// ── TaskList Tool ────────────────────────────────────────

pub struct TaskListTool {
    store: TaskStore,
}

impl TaskListTool {
    pub fn new(store: TaskStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TaskListTool {
    fn name(&self) -> &str {
        "TaskList"
    }

    fn description(&self) -> &str {
        "List all tasks. Shows ID, subject, status, owner, and unresolved blockers."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    async fn call(&self, _input: Value, _ctx: &ToolContext) -> ToolResult {
        let tasks = self.store.list().await;
        if tasks.is_empty() {
            return ToolResult::text("No tasks.");
        }

        // Filter blockedBy to only include unresolved (non-completed) tasks
        let completed_ids: Vec<String> = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .map(|t| t.id.clone())
            .collect();

        let mut output = String::new();
        for task in &tasks {
            let status_icon = match task.status {
                TaskStatus::Pending => "○",
                TaskStatus::InProgress => "●",
                TaskStatus::Completed => "✓",
            };
            let owner_str = task.owner.as_deref().unwrap_or("");
            let owner_display = if owner_str.is_empty() {
                String::new()
            } else {
                format!(" [{}]", owner_str)
            };

            let active_blockers: Vec<&str> = task
                .blocked_by
                .iter()
                .filter(|b| !completed_ids.contains(b))
                .map(|s| s.as_str())
                .collect();
            let blocked_str = if active_blockers.is_empty() {
                String::new()
            } else {
                format!(" (blocked by: {})", active_blockers.join(", "))
            };

            output.push_str(&format!(
                "  {} #{} {} [{}]{}{}\n",
                status_icon, task.id, task.subject, task.status, owner_display, blocked_str
            ));
        }

        ToolResult::text(output.trim_end().to_string())
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
    fn is_read_only(&self) -> bool {
        true
    }
}

// ── TaskUpdate Tool ──────────────────────────────────────

pub struct TaskUpdateTool {
    store: TaskStore,
}

impl TaskUpdateTool {
    pub fn new(store: TaskStore) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Tool for TaskUpdateTool {
    fn name(&self) -> &str {
        "TaskUpdate"
    }

    fn description(&self) -> &str {
        "Update a task's status, subject, description, owner, or dependencies. Use status 'deleted' to remove a task."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["taskId"],
            "properties": {
                "taskId": {
                    "type": "string",
                    "description": "The ID of the task to update"
                },
                "subject": {
                    "type": "string",
                    "description": "New subject for the task"
                },
                "description": {
                    "type": "string",
                    "description": "New description for the task"
                },
                "activeForm": {
                    "type": "string",
                    "description": "Present continuous form shown in spinner when in_progress"
                },
                "status": {
                    "type": "string",
                    "enum": ["pending", "in_progress", "completed", "deleted"],
                    "description": "New status for the task"
                },
                "owner": {
                    "type": "string",
                    "description": "New owner for the task"
                },
                "addBlocks": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Task IDs that this task blocks"
                },
                "addBlockedBy": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Task IDs that block this task"
                },
                "metadata": {
                    "type": "object",
                    "description": "Metadata keys to merge (null values delete keys)"
                }
            }
        })
    }

    async fn call(&self, input: Value, _ctx: &ToolContext) -> ToolResult {
        let id = match input.get("taskId").and_then(|v| v.as_str()) {
            Some(s) => s,
            None => return ToolResult::error("Missing required 'taskId' parameter"),
        };

        let updates = TaskUpdates {
            subject: input
                .get("subject")
                .and_then(|v| v.as_str())
                .map(String::from),
            description: input
                .get("description")
                .and_then(|v| v.as_str())
                .map(String::from),
            active_form: input
                .get("activeForm")
                .and_then(|v| v.as_str())
                .map(String::from),
            status: input
                .get("status")
                .and_then(|v| v.as_str())
                .map(String::from),
            owner: input
                .get("owner")
                .and_then(|v| v.as_str())
                .map(String::from),
            add_blocks: input.get("addBlocks").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
            }),
            add_blocked_by: input.get("addBlockedBy").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
            }),
            metadata: input
                .get("metadata")
                .and_then(|v| serde_json::from_value::<HashMap<String, Value>>(v.clone()).ok()),
        };

        match self.store.update(id, updates).await {
            Ok(result) => {
                if result.success {
                    if result.updated_fields.is_empty() {
                        ToolResult::text(format!("Task #{} — no changes needed", id))
                    } else {
                        ToolResult::text(format!(
                            "Updated task #{} {}",
                            id,
                            result.updated_fields.join(", ")
                        ))
                    }
                } else {
                    ToolResult::error(result.error.unwrap_or_else(|| "Unknown error".to_string()))
                }
            }
            Err(e) => ToolResult::error(format!("Failed to update task: {}", e)),
        }
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }
}
