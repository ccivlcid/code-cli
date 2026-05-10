//! File-backed task store with in-memory cache.
//!
//! Tasks live at `.code-cli/tasks/<session>/<id>.json`. The store loads
//! all of them on `load()`, keeps the working set in memory behind a
//! `tokio::sync::Mutex`, and persists each mutation back to disk so the
//! engine can crash between turns without losing progress.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

use super::types::{Task, TaskStatus, TaskUpdates, UpdateResult};

#[derive(Debug)]
pub struct TaskStore {
    inner: Arc<Mutex<TaskStoreInner>>,
}

#[derive(Debug)]
struct TaskStoreInner {
    tasks: Vec<Task>,
    next_id: u32,
    dir: PathBuf,
}

impl TaskStore {
    /// Create a new task store rooted at the given directory.
    pub fn new(base_dir: &Path, session_id: &str) -> Self {
        let dir = base_dir.join(".code-cli").join("tasks").join(session_id);
        Self {
            inner: Arc::new(Mutex::new(TaskStoreInner {
                tasks: Vec::new(),
                next_id: 1,
                dir,
            })),
        }
    }

    /// Load tasks from disk (call once at startup).
    pub async fn load(&self) -> anyhow::Result<()> {
        let mut inner = self.inner.lock().await;
        if !inner.dir.exists() {
            return Ok(());
        }
        let mut entries = tokio::fs::read_dir(&inner.dir).await?;
        let mut max_id: u32 = 0;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let data = tokio::fs::read_to_string(&path).await?;
            if let Ok(task) = serde_json::from_str::<Task>(&data) {
                if let Ok(id_num) = task.id.parse::<u32>() {
                    max_id = max_id.max(id_num);
                }
                inner.tasks.push(task);
            }
        }
        inner.next_id = max_id + 1;
        Ok(())
    }

    async fn save_task(dir: &Path, task: &Task) -> anyhow::Result<()> {
        tokio::fs::create_dir_all(dir).await?;
        let path = dir.join(format!("{}.json", task.id));
        let json = serde_json::to_string_pretty(task)?;
        tokio::fs::write(path, json).await?;
        Ok(())
    }

    async fn delete_task_file(dir: &Path, id: &str) -> anyhow::Result<()> {
        let path = dir.join(format!("{}.json", id));
        if path.exists() {
            tokio::fs::remove_file(path).await?;
        }
        Ok(())
    }

    pub async fn create(
        &self,
        subject: String,
        description: String,
        active_form: Option<String>,
        metadata: Option<HashMap<String, Value>>,
    ) -> anyhow::Result<Task> {
        let mut inner = self.inner.lock().await;
        let id = inner.next_id.to_string();
        inner.next_id += 1;
        let task = Task {
            id,
            subject,
            description,
            active_form,
            owner: None,
            status: TaskStatus::Pending,
            blocks: Vec::new(),
            blocked_by: Vec::new(),
            metadata,
        };
        Self::save_task(&inner.dir, &task).await?;
        inner.tasks.push(task.clone());
        Ok(task)
    }

    pub async fn get(&self, id: &str) -> Option<Task> {
        let inner = self.inner.lock().await;
        inner.tasks.iter().find(|t| t.id == id).cloned()
    }

    pub async fn list(&self) -> Vec<Task> {
        let inner = self.inner.lock().await;
        // Filter out internal tasks and return summary
        inner
            .tasks
            .iter()
            .filter(|t| {
                t.metadata
                    .as_ref()
                    .and_then(|m| m.get("_internal"))
                    .is_none()
            })
            .cloned()
            .collect()
    }

    pub async fn update(&self, id: &str, updates: TaskUpdates) -> anyhow::Result<UpdateResult> {
        let mut inner = self.inner.lock().await;
        let idx = match inner.tasks.iter().position(|t| t.id == id) {
            Some(i) => i,
            None => {
                return Ok(UpdateResult {
                    success: false,
                    updated_fields: vec![],
                    error: Some(format!("Task {} not found", id)),
                });
            }
        };

        let mut updated_fields = Vec::new();

        // Handle deletion
        if updates.status.as_deref() == Some("deleted") {
            let deleted_id = inner.tasks[idx].id.clone();
            inner.tasks.remove(idx);
            // Remove references from remaining tasks
            for task in &mut inner.tasks {
                task.blocks.retain(|b| b != &deleted_id);
                task.blocked_by.retain(|b| b != &deleted_id);
            }
            // Persist all remaining tasks
            for task in &inner.tasks {
                Self::save_task(&inner.dir, task).await?;
            }
            Self::delete_task_file(&inner.dir, &deleted_id).await?;
            return Ok(UpdateResult {
                success: true,
                updated_fields: vec!["deleted".to_string()],
                error: None,
            });
        }

        // Apply simple field updates
        if let Some(subject) = &updates.subject
            && inner.tasks[idx].subject != *subject
        {
            inner.tasks[idx].subject = subject.clone();
            updated_fields.push("subject".to_string());
        }
        if let Some(desc) = &updates.description
            && inner.tasks[idx].description != *desc
        {
            inner.tasks[idx].description = desc.clone();
            updated_fields.push("description".to_string());
        }
        if let Some(af) = &updates.active_form {
            inner.tasks[idx].active_form = Some(af.clone());
            updated_fields.push("activeForm".to_string());
        }
        if let Some(owner) = &updates.owner {
            inner.tasks[idx].owner = Some(owner.clone());
            updated_fields.push("owner".to_string());
        }
        if let Some(status_str) = &updates.status
            && let Some(new_status) = TaskStatus::from_str(status_str)
            && inner.tasks[idx].status != new_status
        {
            inner.tasks[idx].status = new_status;
            updated_fields.push("status".to_string());
        }

        // Dependency management — collect changes first, apply after
        let id_owned = id.to_string();
        if let Some(add_blocks) = &updates.add_blocks {
            for block_id in add_blocks {
                if !inner.tasks[idx].blocks.contains(block_id) {
                    inner.tasks[idx].blocks.push(block_id.clone());
                }
                // Add reverse reference on the blocked task
                if let Some(blocked_idx) = inner.tasks.iter().position(|t| t.id == *block_id)
                    && !inner.tasks[blocked_idx].blocked_by.contains(&id_owned)
                {
                    inner.tasks[blocked_idx].blocked_by.push(id_owned.clone());
                    Self::save_task(&inner.dir, &inner.tasks[blocked_idx]).await?;
                }
            }
            if !add_blocks.is_empty() {
                updated_fields.push("blocks".to_string());
            }
        }
        if let Some(add_blocked_by) = &updates.add_blocked_by {
            for blocker_id in add_blocked_by {
                if !inner.tasks[idx].blocked_by.contains(blocker_id) {
                    inner.tasks[idx].blocked_by.push(blocker_id.clone());
                }
                // Add reverse reference on the blocker task
                if let Some(blocker_idx) = inner.tasks.iter().position(|t| t.id == *blocker_id)
                    && !inner.tasks[blocker_idx].blocks.contains(&id_owned)
                {
                    inner.tasks[blocker_idx].blocks.push(id_owned.clone());
                    Self::save_task(&inner.dir, &inner.tasks[blocker_idx]).await?;
                }
            }
            if !add_blocked_by.is_empty() {
                updated_fields.push("blockedBy".to_string());
            }
        }

        // Merge metadata
        if let Some(new_meta) = &updates.metadata {
            let meta = inner.tasks[idx].metadata.get_or_insert_with(HashMap::new);
            for (k, v) in new_meta {
                if v.is_null() {
                    meta.remove(k);
                } else {
                    meta.insert(k.clone(), v.clone());
                }
            }
            updated_fields.push("metadata".to_string());
        }

        Self::save_task(&inner.dir, &inner.tasks[idx]).await?;
        Ok(UpdateResult {
            success: true,
            updated_fields,
            error: None,
        })
    }
}

impl Clone for TaskStore {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}
