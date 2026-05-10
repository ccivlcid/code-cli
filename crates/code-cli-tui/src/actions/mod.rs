//! Deferred action handlers and background polling.

mod mcp;
mod pending;
mod polling;
mod session_actions;

pub(crate) use pending::{handle_pending_actions, reject_if_background_running};
pub(crate) use polling::{
    poll_ask_user_prompts, poll_background_tasks, poll_cron_tasks, poll_pen_events, poll_pen_prep,
    poll_permissions,
};
