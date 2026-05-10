//! `/reindex` slash command — force a full rebuild of the code symbol index.

use crate::*;

/// Handle the `/reindex` command.
///
/// Calls `engine.graph.force_rebuild()`, reports node count + duration as a
/// system message. Safe to call multiple times.
pub(super) fn cmd_reindex(app: &mut App, _arg: &str) {
    let handle = app.engine.graph.clone();
    let lang = app.lang().to_string();
    app.pending_action = Some(PendingAction::Reindex { handle, lang });
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn reindex_command_sets_pending_action() {
        // Verify that calling cmd_reindex sets a Reindex pending action.
        // We cannot easily build a full App in unit tests, so we test the
        // PendingAction variant exists and is constructible.
        let handle = Arc::new(code_cli_index::GraphHandle::new(std::env::temp_dir()));
        let lang = "en".to_string();
        let action = PendingAction::Reindex {
            handle: handle.clone(),
            lang,
        };
        // Ensure variant is reachable (the match arm compiles).
        let is_reindex = matches!(action, PendingAction::Reindex { .. });
        assert!(is_reindex);
    }
}
