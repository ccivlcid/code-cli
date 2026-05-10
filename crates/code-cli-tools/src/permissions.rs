//! Permission system for tool execution safety.
//!
//! Three layers, one per submodule:
//!
//! - [`commands`] — bash command risk classification (dangerous executors,
//!   system commands, package runners, pipes, chains, redirects).
//! - [`paths`] — write-path safety (protected files/dirs, Windows NTFS /
//!   UNC / 8.3 short-name bypasses).
//! - [`approval`] — `PermissionMode` × `ApprovalMode` auto-allow logic.

mod approval;
mod commands;
mod paths;

pub use approval::{ApprovalMode, should_auto_allow, should_auto_allow_with_approval};
pub use commands::{CommandRisk, classify_command};
pub use paths::check_path_safety;
