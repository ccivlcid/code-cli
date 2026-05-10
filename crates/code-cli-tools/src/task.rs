//! Task management tools for tracking work items.
//!
//! Tasks are persisted as JSON files at `.code-cli/tasks/<session>/<id>.json`,
//! supporting multi-agent swarm scenarios where one agent creates work and
//! another claims it. Internals split into:
//!
//! - [`types`] — `Task`, `TaskStatus`, `TaskUpdates`, `UpdateResult`.
//! - [`store`] — `TaskStore` (file-backed, in-memory cache).
//! - [`tools`] — `TaskCreate` / `TaskGet` / `TaskList` / `TaskUpdate` model-callable tools.

mod store;
mod tools;
mod types;

pub use store::TaskStore;
pub use tools::{TaskCreateTool, TaskGetTool, TaskListTool, TaskUpdateTool};
pub use types::{Task, TaskStatus, TaskUpdates, UpdateResult};
