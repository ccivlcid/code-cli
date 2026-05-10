//! Body content for each side-panel tab.
//!
//! Each `*_lines` function builds the scrollable body for one tab. They
//! stay short by delegating each section to a `push_*` helper that owns
//! one header + one block of rows. Internals split per-tab:
//!
//! - [`activity`] — consensus / swarm cards, current op, recent activity,
//!   timeline.
//! - [`files`] — paginated file activity.
//! - [`checks`] — verification command list.
//! - [`context`] — run profile + context budget + session metrics.

mod activity;
mod checks;
mod context;
mod files;

pub(super) use activity::activity_lines;
pub(super) use checks::check_lines;
pub(super) use context::context_lines;
pub(super) use files::file_lines;
