//! Keyboard input handling — one module per overlay/mode state.

mod ask_user;
mod changes;
mod conversation_search;
mod history_search;
mod mcp_ui;
mod menu;
mod normal;
mod permission;
mod picker;
mod shared;
mod streaming;
mod tool_output;
mod view;
mod vim_normal;

pub(super) use ask_user::handle_key_ask_user;
pub(super) use changes::handle_key_changes_viewer;
pub(super) use conversation_search::handle_key_conversation_search;
pub(super) use history_search::handle_key_history_search;
pub(super) use mcp_ui::handle_key_mcp_ui;
pub(super) use menu::handle_key_menu;
pub(super) use normal::handle_key_normal;
pub(super) use permission::handle_key_permission;
pub(super) use picker::handle_key_picker;
pub(super) use streaming::handle_key_streaming;
// Exposed one level up (`event::cancel_streaming`) so the `/talk` interject
// path in `actions::pending` can reuse the streaming-mode cancel without
// owning a copy of its bookkeeping.
pub(crate) use streaming::cancel_streaming;
pub(super) use tool_output::handle_key_tool_output_viewer;
pub(super) use view::handle_key_file_viewer;
pub(super) use vim_normal::handle_key_vim_normal;
