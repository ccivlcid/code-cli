//! State model for the right-side developer workspace.
//!
//! Rendering reads this state directly. Stream and input handlers are the only
//! places that mutate it, so the UI does not need to parse rendered chat text.
//!
//! Split into submodules so each file stays under the project's 500-line
//! budget. Mirrors the layout used by `render/side_panel/`.

mod file_activity;
mod graph_activity;
mod helpers;
mod state;
mod types;

#[cfg(test)]
mod tests;

pub(crate) use graph_activity::format_graph_result_text;
pub(crate) use state::WorkspaceState;
pub(crate) use types::{
    ActivityStatus, CheckActivity, FileAction, FileActivity, GraphActivity, SidePanelTab, Toast,
    TurnSummary,
};
