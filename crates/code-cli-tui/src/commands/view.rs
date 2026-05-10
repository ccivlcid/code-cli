//! `/view <path>` — open a single file in a read-only overlay.
//!
//! Distinct from `@`-mention (which embeds file contents into the next user
//! message). `/view` is purely a local pager: nothing is sent to the LLM.

use crate::*;

pub(super) fn cmd_view(app: &mut App, arg: &str) {
    app.open_file_viewer(arg);
}
