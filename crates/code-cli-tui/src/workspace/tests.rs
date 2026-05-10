//! Integration-style tests for WorkspaceState behavior.
//!
//! Lives outside `state.rs` so the production module stays under the
//! 500-line file budget. Tests rely only on the `pub(crate)` surface plus
//! the `pub(super)` view that mod.rs grants this module.

use serde_json::json;

use super::state::WorkspaceState;
use super::types::{ActivityStatus, FileAction, SidePanelTab};

#[test]
fn records_file_activity_and_tool_result() {
    let mut workspace = WorkspaceState::new();
    workspace.record_tool_start(
        "toolu-read",
        "Read",
        "Read(src/main.rs)",
        &json!({ "file_path": "src/main.rs" }),
    );
    assert_eq!(workspace.file_activity.len(), 1);
    assert_eq!(workspace.file_activity[0].action, FileAction::Read);
    assert_eq!(
        workspace.file_activity[0].last_status,
        ActivityStatus::Running
    );

    workspace.record_tool_result_with_input(Some("toolu-read"), "Read", "10 lines", false, None);
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Success);
    assert_eq!(
        workspace.file_activity[0].last_status,
        ActivityStatus::Success
    );
}

#[test]
fn records_check_command_status() {
    let mut workspace = WorkspaceState::new();
    workspace.record_tool_start(
        "toolu-bash",
        "Bash",
        "Bash($ cargo test -p code-cli-tui)",
        &json!({ "command": "cargo test -p code-cli-tui" }),
    );
    assert_eq!(workspace.checks.len(), 1);
    assert_eq!(workspace.checks[0].status, ActivityStatus::Running);

    workspace.record_tool_result_with_input(Some("toolu-bash"), "Bash", "15 passed", false, None);
    assert_eq!(workspace.checks[0].status, ActivityStatus::Success);
    assert_eq!(workspace.checks[0].summary, "15 passed");
}

#[test]
fn records_verify_outcome_as_check_and_activity() {
    let mut workspace = WorkspaceState::new();
    let passed = code_cli_core::verify::VerifyOutcome {
        exit_code: Some(0),
        output: String::new(),
        success: true,
        cancelled: false,
        timed_out: false,
    };

    workspace.record_verify_outcome("cargo check --workspace", 1, 2, &passed);

    assert_eq!(workspace.checks.len(), 1);
    assert_eq!(workspace.checks[0].tool_use_id, None);
    assert_eq!(workspace.checks[0].command, "cargo check --workspace");
    assert_eq!(workspace.checks[0].status, ActivityStatus::Success);
    assert!(workspace.checks[0].summary.contains("1/2 verify passed"));
    assert_eq!(workspace.activity_items[0].label, "Verify");
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Success);
    assert!(workspace.last_error.is_none());
}

#[test]
fn failed_verify_outcome_sets_check_and_attention_state() {
    let mut workspace = WorkspaceState::new();
    let failed = code_cli_core::verify::VerifyOutcome {
        exit_code: Some(101),
        output: "compile error".to_string(),
        success: false,
        cancelled: false,
        timed_out: false,
    };

    workspace.record_verify_outcome("cargo test -p code-cli-tui", 2, 2, &failed);

    assert_eq!(workspace.checks.len(), 1);
    assert_eq!(workspace.checks[0].status, ActivityStatus::Error);
    assert!(workspace.checks[0].summary.contains("exit 101"));
    assert_eq!(workspace.activity_items[0].label, "Verify");
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Error);
    assert!(
        workspace
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("cargo test -p code-cli-tui"))
    );
}

#[test]
fn records_external_worktree_changes_as_file_activity() {
    let mut workspace = WorkspaceState::new();
    workspace.record_worktree_changed(&[
        "crates/code-cli-tui/src/stream.rs".to_string(),
        "docs/image.png".to_string(),
    ]);

    assert_eq!(workspace.file_activity.len(), 2);
    assert_eq!(workspace.file_activity[0].action, FileAction::Modify);
    assert_eq!(
        workspace.file_activity[0].last_status,
        ActivityStatus::Success
    );
    assert_eq!(workspace.activity_items[0].label, "Files");
    assert!(workspace.activity_items[0].detail.contains("2 files"));
}

#[test]
fn records_graph_query_activity_and_result_rollup() {
    let mut workspace = WorkspaceState::new();
    let input = json!({
        "query": "AuthService",
        "edge_traversal": true
    });
    let summary = json!([
        {
            "node": {"id": "AuthService::login", "file": "src/auth.rs"},
            "edges_out": [
                {
                    "relation": "calls",
                    "target_id": "TokenStore::save",
                    "target_node": {"id": "TokenStore::save", "file": "src/token.rs"}
                }
            ]
        }
    ])
    .to_string();

    workspace.record_tool_start(
        "toolu-graph",
        "GraphQuery",
        "GraphQuery(AuthService)",
        &input,
    );
    assert_eq!(workspace.graph_activity.len(), 1);
    assert_eq!(workspace.graph_activity[0].status, ActivityStatus::Running);

    workspace.record_tool_result_with_input(
        Some("toolu-graph"),
        "GraphQuery",
        &summary,
        false,
        Some(&input),
    );

    let graph = &workspace.graph_activity[0];
    assert_eq!(graph.status, ActivityStatus::Success);
    assert_eq!(graph.query, "AuthService");
    assert_eq!(graph.node_count, 2);
    assert_eq!(graph.file_count, 2);
    assert_eq!(graph.edge_count, 1);
    assert_eq!(graph.preview[0], "AuthService::login");
}

#[test]
fn matches_results_to_running_tool_name() {
    let mut workspace = WorkspaceState::new();
    workspace.record_tool_start(
        "toolu-read",
        "Read",
        "Read(src/main.rs)",
        &json!({ "file_path": "src/main.rs" }),
    );
    workspace.record_tool_start(
        "toolu-bash",
        "Bash",
        "Bash($ cargo check -p code-cli-tui)",
        &json!({ "command": "cargo check -p code-cli-tui" }),
    );

    workspace.record_tool_result_with_input(Some("toolu-read"), "Read", "10 lines", false, None);
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Success);
    assert_eq!(workspace.activity_items[1].status, ActivityStatus::Running);

    workspace.record_tool_result_with_input(Some("toolu-bash"), "Bash", "finished", false, None);
    assert_eq!(workspace.activity_items[1].status, ActivityStatus::Success);
}

#[test]
fn matches_file_results_to_their_input_path() {
    let mut workspace = WorkspaceState::new();
    let first = json!({
        "file_path": "docs/one.md",
        "content": "# One\n"
    });
    let second = json!({
        "file_path": "docs/two.md",
        "content": "# Two\n"
    });
    workspace.record_tool_start("toolu-one", "Write", "Write(docs/one.md)", &first);
    workspace.record_tool_start("toolu-two", "Write", "Write(docs/two.md)", &second);

    workspace.record_tool_result_with_input(
        Some("toolu-one"),
        "Write",
        "created docs/one.md",
        false,
        Some(&first),
    );

    assert_eq!(
        workspace.file_activity[0].last_status,
        ActivityStatus::Success
    );
    assert_eq!(
        workspace.file_activity[1].last_status,
        ActivityStatus::Running
    );
}

#[test]
fn matches_activity_results_to_their_input() {
    let mut workspace = WorkspaceState::new();
    let first = json!({ "command": "cargo test -p code-cli-core" });
    let second = json!({ "command": "cargo test -p code-cli-tui" });
    workspace.record_tool_start(
        "toolu-core",
        "Bash",
        "Bash($ cargo test -p code-cli-core)",
        &first,
    );
    workspace.record_tool_start(
        "toolu-tui",
        "Bash",
        "Bash($ cargo test -p code-cli-tui)",
        &second,
    );

    workspace.record_tool_result_with_input(
        Some("toolu-core"),
        "Bash",
        "core passed",
        false,
        Some(&first),
    );

    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Success);
    assert_eq!(workspace.activity_items[1].status, ActivityStatus::Running);
    assert_eq!(workspace.checks[0].status, ActivityStatus::Success);
    assert_eq!(workspace.checks[1].status, ActivityStatus::Running);
}

#[test]
fn cycles_tabs_in_both_directions() {
    let mut workspace = WorkspaceState::new();
    assert_eq!(workspace.active_tab, SidePanelTab::Activity);
    workspace.next_tab();
    assert_eq!(workspace.active_tab, SidePanelTab::Files);
    workspace.previous_tab();
    assert_eq!(workspace.active_tab, SidePanelTab::Activity);
    workspace.previous_tab();
    assert_eq!(workspace.active_tab, SidePanelTab::Context);
}

#[test]
fn panel_scroll_resets_when_context_changes() {
    let mut workspace = WorkspaceState::new();
    workspace.scroll_side_panel_down(12);
    assert!(workspace.side_panel_scroll > 0);

    workspace.next_tab();
    assert_eq!(workspace.side_panel_scroll, 0);

    workspace.scroll_side_panel_down(5);
    workspace.begin_turn();
    assert_eq!(workspace.side_panel_scroll, 0);
}

/// Mouse-drag on the scrollbar thumb calls `set_side_panel_scroll` with an
/// absolute row-derived offset, so the setter must clamp to the per-tab cap
/// instead of trusting the caller. Otherwise a click below the thumb track
/// could leave the panel scrolled past the end of its content.
#[test]
fn set_side_panel_scroll_clamps_to_per_tab_cap() {
    let mut workspace = WorkspaceState::new();
    workspace.scroll_side_panel_down(u16::MAX);
    let cap = workspace.side_panel_scroll;
    assert!(cap > 0);

    workspace.set_side_panel_scroll(u16::MAX);
    assert_eq!(workspace.side_panel_scroll, cap);

    workspace.set_side_panel_scroll(0);
    assert_eq!(workspace.side_panel_scroll, 0);
}

#[test]
fn activity_scroll_cap_includes_full_timeline() {
    let mut workspace = WorkspaceState::new();
    for idx in 0..30 {
        workspace.record_info("Tool", &format!("activity {idx}"));
    }

    workspace.scroll_side_panel_down(u16::MAX);

    assert!(
        workspace.side_panel_scroll > 25,
        "activity timeline should be scrollable past the old 8-row detail slice"
    );
}

#[test]
fn records_permission_timeline_events() {
    let mut workspace = WorkspaceState::new();

    workspace.record_permission_requested("Write", "src/main.rs");
    workspace.record_permission_answered("Write", "allowed");

    assert_eq!(workspace.activity_items.len(), 2);
    assert_eq!(workspace.activity_items[0].label, "Permission");
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Info);
    assert!(workspace.activity_items[0].detail.contains("requested"));
    assert!(workspace.activity_items[1].detail.contains("allowed"));
}

#[test]
fn records_response_metrics_as_success_timeline_event() {
    let mut workspace = WorkspaceState::new();

    workspace.record_response_metrics("openai/gpt-test | total 1s | first 200ms | 25.0 tok/s");

    assert_eq!(workspace.activity_items.len(), 1);
    assert_eq!(workspace.activity_items[0].label, "Response");
    assert_eq!(workspace.activity_items[0].status, ActivityStatus::Success);
    assert!(workspace.activity_items[0].detail.contains("25.0 tok/s"));
}
