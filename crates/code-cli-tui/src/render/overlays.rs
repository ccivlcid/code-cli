//! Modal overlays: auth setup, interview prompt, permission dialog,
//! jump-to-bottom pill, slash-command menu.
//!
//! Each overlay lives in its own submodule so it can be reasoned about
//! without dragging in unrelated visuals. `shared` holds the helpers
//! every overlay reaches for: the resize-too-small fallback hint and the
//! width-aware text wrapper.

mod auth;
mod command_menu;
mod interview;
mod jump_to_bottom;
mod permission;
mod shared;

pub(crate) use auth::render_auth_setup_prompt;
pub(crate) use command_menu::render_command_menu;
pub(crate) use interview::render_interview_prompt;
pub(crate) use jump_to_bottom::render_jump_to_bottom;
pub(crate) use permission::render_permission_prompt;
