//! LSP (Language Server Protocol) tool.
//!
//! Provides code intelligence operations: go to definition, find references,
//! hover, document/workspace symbols, prepare-rename, code actions, and
//! pull diagnostics — all read-only. Internals split into:
//!
//! - [`manager`] — server pool keyed on file extension.
//! - [`format`] — JSON-extraction + formatter helpers shared by every op.
//! - [`handlers`] — per-operation request handlers.
//! - [`tool`] — `LspTool` request validation + dispatch.

mod format;
mod handlers;
mod manager;
mod tool;

pub use manager::LspManager;
pub use tool::LspTool;
