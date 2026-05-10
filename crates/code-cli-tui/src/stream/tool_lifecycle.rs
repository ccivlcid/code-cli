//! Tool start / tool result handlers. They mutate engine-side workspace
//! state, the active-tools indicator, the per-turn tool count tally, and
//! append a compact line to the streaming response buffer.

use super::file_change::{file_change_result_text, format_file_change_card};
use crate::tools_display::{format_elapsed, format_tool_start, format_tool_start_line, short_path};
use crate::workspace::format_graph_result_text;
use crate::*;

pub(super) fn handle_tool_start(
    app: &mut App,
    tool_use_id: &str,
    name: &str,
    input: &serde_json::Value,
) {
    app.begin_active_tool(tool_use_id, name);
    app.pending_tool_inputs
        .push((tool_use_id.to_string(), name.to_string(), input.clone()));
    if let Some(entry) = app.turn_tool_counts.iter_mut().find(|(n, _)| *n == name) {
        entry.1 += 1;
    } else {
        app.turn_tool_counts.push((name.to_string(), 1));
    }
    if let Some(entry) = app.session_tool_counts.iter_mut().find(|(n, _)| *n == name) {
        entry.1 += 1;
    } else {
        app.session_tool_counts.push((name.to_string(), 1));
    }
    // Detect "Grep called before the first GraphQuery in this turn". We only
    // count it once per turn — at the moment GraphQuery is first invoked
    // (turn_tool_counts has just been bumped, so count == 1 means this is
    // the first GraphQuery call in the turn).
    if is_grep_before_graph_anti_pattern(name, &app.turn_tool_counts) {
        app.grep_before_graph_in_turn += 1;
    }
    let detail = format_tool_start(name, input);
    app.set_turn_notice(
        ActivityStatus::Running,
        format!("Running {name}"),
        detail.clone(),
        None,
    );
    app.workspace
        .record_tool_start(tool_use_id, name, &detail, input);
    app.streaming_cache.response.push_str(&format!(
        "\n{}\n",
        format_tool_start_line(tool_use_id, &detail)
    ));
}

pub(super) fn handle_tool_result(
    app: &mut App,
    tool_use_id: &str,
    tool_name: &str,
    summary: String,
    content: String,
    is_error: bool,
) {
    let elapsed = app
        .finish_active_tool(tool_use_id, tool_name)
        .map(format_elapsed)
        .unwrap_or_default();
    let time_str = if elapsed.is_empty() {
        String::new()
    } else {
        format!(" ({})", elapsed)
    };
    let input = take_pending_tool_input(app, tool_use_id, tool_name);
    let result_text = format_tool_result_text(tool_name, &summary, is_error, input.as_ref());
    app.set_turn_notice(
        if is_error {
            ActivityStatus::Error
        } else {
            ActivityStatus::Success
        },
        if is_error {
            format!("{tool_name} failed")
        } else {
            format!("{tool_name} complete")
        },
        result_text.clone(),
        if is_error {
            Some(std::time::Duration::from_secs(8))
        } else {
            Some(std::time::Duration::from_secs(4))
        },
    );
    let file_change = input
        .as_ref()
        .and_then(|input| format_file_change_card(tool_name, input, is_error));
    app.push_tool_output(tool_output_record(
        tool_name.to_string(),
        summary.clone(),
        content,
        is_error,
        Some(tool_use_id.to_string()),
    ));
    app.workspace.record_tool_result_with_input(
        Some(tool_use_id),
        tool_name,
        &result_text,
        is_error,
        input.as_ref(),
    );
    app.streaming_cache
        .response
        .push_str(&format!("   \u{23BF} {}{}\n", result_text, time_str));
    if let Some(card) = file_change {
        app.streaming_cache.response.push_str(&card);
    }
    maybe_show_undo_hint(app, tool_name, is_error);
}

/// React to a completed edit-journal-producing tool call (Edit / Write /
/// AstEdit). On a successful one we (1) refresh the cached undo-pending
/// count for the status-bar badge and (2) fire the one-time `/undo`
/// discovery hint per CLI process. The hint flag is intentionally
/// process-local: not persisted to session, not reset on turn boundaries.
fn maybe_show_undo_hint(app: &mut App, tool_name: &str, is_error: bool) {
    if is_error || !is_journal_edit_tool(tool_name) {
        return;
    }
    crate::commands::refresh_undo_pending_count(app);
    if should_show_undo_hint(tool_name, is_error, app.undo_hint_shown) {
        app.undo_hint_shown = true;
        app.push_system_msg(i18n::t("msg.undo.first_hint", app.lang()).to_string());
    }
}

fn is_journal_edit_tool(tool_name: &str) -> bool {
    matches!(tool_name, "Edit" | "Write" | "AstEdit")
}

fn should_show_undo_hint(tool_name: &str, is_error: bool, already_shown: bool) -> bool {
    !is_error && !already_shown && is_journal_edit_tool(tool_name)
}

pub(super) fn handle_tool_progress(app: &mut App, message: &str) {
    let detail = message.trim();
    if detail.is_empty() {
        return;
    }
    let (status, title) = if detail.contains(" Failed:") || detail.contains(" Error:") {
        (ActivityStatus::Error, "Sub-agent needs attention")
    } else if detail.contains(" Completed:") {
        (ActivityStatus::Success, "Sub-agent complete")
    } else {
        (ActivityStatus::Running, "Sub-agent working")
    };
    app.set_turn_notice(status, title, detail, None);
    app.workspace.record_info("Sub-agent", detail);
    update_agent_tool_status(app, detail);
    app.streaming_cache
        .response
        .push_str(&format!("   | {}\n", detail));
}

fn update_agent_tool_status(app: &mut App, detail: &str) {
    let Some(event) = agent_tool_progress_event(detail) else {
        return;
    };
    if detail.starts_with("[agent-tool] Started:") || app.swarm_status.is_none() {
        app.start_swarm_status(1);
    }
    app.update_swarm_status(&event);
    if event.status != code_cli_core::swarm::SwarmProgressStatus::Started {
        let failed = usize::from(event.status == code_cli_core::swarm::SwarmProgressStatus::Failed);
        let completed =
            usize::from(event.status == code_cli_core::swarm::SwarmProgressStatus::Completed);
        app.finish_swarm_status(completed, failed, std::time::Duration::from_secs(20));
    }
}

fn agent_tool_progress_event(message: &str) -> Option<code_cli_core::swarm::SwarmProgressEvent> {
    let rest = message.strip_prefix("[agent-tool] ")?;
    if let Some(label) = rest.strip_prefix("Started: ") {
        return Some(code_cli_core::swarm::SwarmProgressEvent::started(
            "agent-tool",
            "agent-tool",
            label,
        ));
    }
    if let Some(label) = rest.strip_prefix("Completed: ") {
        return Some(code_cli_core::swarm::SwarmProgressEvent::completed(
            "agent-tool",
            "agent-tool",
            label,
            "completed".to_string(),
        ));
    }
    if let Some(error) = rest.strip_prefix("Failed: ") {
        return Some(code_cli_core::swarm::SwarmProgressEvent::failed(
            "agent-tool",
            "agent-tool",
            "Agent tool",
            error.to_string(),
        ));
    }
    if let Some(tool) = rest.strip_prefix("Tool started: ") {
        let label = format!("Agent tool - {tool}");
        return Some(code_cli_core::swarm::SwarmProgressEvent::started(
            "agent-tool",
            &agent_tool_child_task_id(tool),
            &label,
        ));
    }
    if let Some(preview) = rest.strip_prefix("Tool ok: ") {
        let label = format!("Agent tool - {preview}");
        return Some(code_cli_core::swarm::SwarmProgressEvent::completed(
            "agent-tool",
            &agent_tool_child_task_id(preview),
            &label,
            "completed".to_string(),
        ));
    }
    if let Some(preview) = rest.strip_prefix("Tool error: ") {
        let label = format!("Agent tool - {preview}");
        return Some(code_cli_core::swarm::SwarmProgressEvent::failed(
            "agent-tool",
            &agent_tool_child_task_id(preview),
            &label,
            preview.to_string(),
        ));
    }
    if let Some(error) = rest.strip_prefix("Error: ") {
        let label = format!("Agent tool - {error}");
        return Some(code_cli_core::swarm::SwarmProgressEvent::failed(
            "agent-tool",
            &agent_tool_child_task_id(error),
            &label,
            error.to_string(),
        ));
    }
    None
}

fn agent_tool_child_task_id(label: &str) -> String {
    format!(
        "agent-tool-{}",
        code_cli_core::compaction::truncate_utf8(label, 48)
    )
}

/// Format a tool result into a concise one-line summary for the messages
/// pane. The shape varies by tool: Read shows line count, Glob shows file
/// count, Bash shows the first stdout line plus output line count, etc.
fn format_tool_result_text(
    tool_name: &str,
    summary: &str,
    is_error: bool,
    input: Option<&serde_json::Value>,
) -> String {
    let line_count = result_line_count(summary);
    let first_line = || first_meaningful_line(summary).unwrap_or_default();
    if is_error {
        return match tool_name {
            "Read" => format!("failed to read {} - {}", input_path(input), first_line()),
            "Bash" => format!("failed - {}", first_line()),
            _ => format!("failed - {}", first_line()),
        };
    }
    match tool_name {
        "Read" => format_read_result_text(summary, input, line_count),
        "Edit" => input
            .and_then(file_change_result_text)
            .map(|text| format!("applied - {text}"))
            .unwrap_or_else(|| "applied".to_string()),
        "Write" => input
            .and_then(file_change_result_text)
            .map(|text| format!("saved - {text}"))
            .unwrap_or_else(|| "saved".to_string()),
        "Glob" => format!("{} files", line_count),
        "Grep" if line_count > 1 => format!("{} results", line_count),
        "GraphQuery" => format_graph_result_text(summary),
        "Bash" => format_bash_result_text(summary, line_count),
        _ if line_count > 1 => format!("{} ({} lines)", first_line(), line_count),
        _ => first_line(),
    }
}

fn format_read_result_text(
    summary: &str,
    input: Option<&serde_json::Value>,
    line_count: usize,
) -> String {
    let path = input_path(input);
    if let Some(range) = parse_read_footer(summary) {
        return format!(
            "read {path} - lines {}-{} ({} total)",
            range.start, range.end, range.total
        );
    }
    format!("read {path} - {line_count} lines")
}

fn format_bash_result_text(summary: &str, line_count: usize) -> String {
    if let Some(line) = bash_success_signal(summary) {
        return format!("passed - {line}");
    }
    match first_meaningful_line(summary) {
        Some(first) if line_count > 1 => format!("ok - {line_count} lines: {first}"),
        Some(first) => format!("ok - {first}"),
        None => "ok - no output".to_string(),
    }
}

fn bash_success_signal(summary: &str) -> Option<String> {
    summary.lines().map(str::trim).find_map(|line| {
        let lower = line.to_ascii_lowercase();
        if lower.contains("test result: ok") || lower.contains("finished") {
            Some(line.chars().take(70).collect())
        } else {
            None
        }
    })
}

fn input_path(input: Option<&serde_json::Value>) -> String {
    input
        .and_then(|value| value.get("file_path"))
        .and_then(|value| value.as_str())
        .map(short_path)
        .unwrap_or_else(|| "?".to_string())
}

fn first_meaningful_line(summary: &str) -> Option<String> {
    summary
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(70).collect())
}

fn result_line_count(summary: &str) -> usize {
    let line_count = if summary.is_empty() {
        0
    } else {
        summary.lines().count()
    };
    if parse_read_footer(summary).is_some() {
        line_count.saturating_sub(1)
    } else {
        line_count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadRange {
    total: usize,
    start: usize,
    end: usize,
}

fn parse_read_footer(summary: &str) -> Option<ReadRange> {
    let footer = summary.lines().last()?.trim();
    let inner = footer.strip_prefix('[')?.strip_suffix(']')?;
    let (total_part, range_part) = inner.split_once(", showing ")?;
    let total = total_part.strip_suffix(" lines total")?.parse().ok()?;
    let (start, end) = range_part.split_once('-')?;
    Some(ReadRange {
        total,
        start: start.parse().ok()?,
        end: end.parse().ok()?,
    })
}

fn take_pending_tool_input(
    app: &mut App,
    tool_use_id: &str,
    tool_name: &str,
) -> Option<serde_json::Value> {
    let idx = app
        .pending_tool_inputs
        .iter()
        .position(|(id, _, _)| id == tool_use_id)
        .or_else(|| {
            app.pending_tool_inputs
                .iter()
                .position(|(_, name, _)| name == tool_name)
        })?;
    Some(app.pending_tool_inputs.remove(idx).2)
}

/// Returns `true` when the just-started tool call represents the
/// "Grep before GraphQuery" anti-pattern: the model is invoking
/// `GraphQuery` for the first time in this turn AND has already used
/// `Grep` at least once in the same turn. The check fires at most once
/// per turn because `turn_tool_counts` is reset at turn boundaries (see
/// `app::turn::reset_workspace_runtime` and `stream::turn_complete`).
fn is_grep_before_graph_anti_pattern(name: &str, turn_tool_counts: &[(String, u32)]) -> bool {
    if name != "GraphQuery" {
        return false;
    }
    if !turn_tool_counts.iter().any(|(n, _)| n == "Grep") {
        return false;
    }
    // Just-bumped count of 1 means this is the first GraphQuery call in
    // the turn. A higher count means we have already attributed the
    // anti-pattern earlier in the turn.
    turn_tool_counts
        .iter()
        .find(|(n, _)| n == "GraphQuery")
        .map(|(_, c)| *c)
        == Some(1)
}

#[cfg(test)]
mod tests {
    use super::{
        ReadRange, agent_tool_progress_event, format_tool_result_text,
        is_grep_before_graph_anti_pattern, parse_read_footer, should_show_undo_hint,
    };
    use code_cli_core::swarm::SwarmProgressStatus;

    #[test]
    fn undo_hint_fires_for_first_successful_edit_write_astedit() {
        for tool in ["Edit", "Write", "AstEdit"] {
            assert!(
                should_show_undo_hint(tool, false, false),
                "expected hint for first {tool} success"
            );
        }
    }

    #[test]
    fn undo_hint_skipped_after_already_shown() {
        assert!(!should_show_undo_hint("Edit", false, true));
        assert!(!should_show_undo_hint("Write", false, true));
    }

    #[test]
    fn undo_hint_skipped_on_error() {
        assert!(!should_show_undo_hint("Edit", true, false));
        assert!(!should_show_undo_hint("Write", true, false));
    }

    #[test]
    fn undo_hint_skipped_for_non_edit_tools() {
        for tool in ["Read", "Grep", "Bash", "GraphQuery", "Glob"] {
            assert!(
                !should_show_undo_hint(tool, false, false),
                "expected no hint for {tool}"
            );
        }
    }

    #[test]
    fn flags_first_graph_query_after_grep() {
        let counts = vec![("Grep".to_string(), 2), ("GraphQuery".to_string(), 1)];
        assert!(is_grep_before_graph_anti_pattern("GraphQuery", &counts));
    }

    #[test]
    fn ignores_subsequent_graph_query_calls_in_same_turn() {
        // Already credited the anti-pattern earlier — second GraphQuery
        // call should not double-count.
        let counts = vec![("Grep".to_string(), 1), ("GraphQuery".to_string(), 2)];
        assert!(!is_grep_before_graph_anti_pattern("GraphQuery", &counts));
    }

    #[test]
    fn ignores_graph_query_when_grep_unused_this_turn() {
        let counts = vec![("GraphQuery".to_string(), 1)];
        assert!(!is_grep_before_graph_anti_pattern("GraphQuery", &counts));
    }

    #[test]
    fn ignores_other_tools() {
        let counts = vec![("Grep".to_string(), 1), ("Read".to_string(), 1)];
        assert!(!is_grep_before_graph_anti_pattern("Read", &counts));
    }

    #[test]
    fn agent_tool_progress_maps_to_workspace_event() {
        let event = agent_tool_progress_event("[agent-tool] Tool started: Read").unwrap();

        assert_eq!(event.agent_id, "agent-tool");
        assert_eq!(event.task_id, "agent-tool-Read");
        assert_eq!(event.status, SwarmProgressStatus::Started);
        assert_eq!(event.task_label, "Agent tool - Read");
    }

    #[test]
    fn agent_tool_result_progress_preserves_success_and_failure_status() {
        let ok = agent_tool_progress_event("[agent-tool] Tool ok: Read -> 3 lines").unwrap();
        let err = agent_tool_progress_event("[agent-tool] Tool error: Bash -> denied").unwrap();

        assert_eq!(ok.status, SwarmProgressStatus::Completed);
        assert_eq!(ok.preview.as_deref(), Some("completed"));
        assert_eq!(err.status, SwarmProgressStatus::Failed);
        assert_eq!(err.preview.as_deref(), Some("Bash -> denied"));
    }

    #[test]
    fn agent_tool_completion_maps_to_success_event() {
        let event = agent_tool_progress_event("[agent-tool] Completed: inspect parser").unwrap();

        assert_eq!(event.status, SwarmProgressStatus::Completed);
        assert_eq!(event.task_label, "inspect parser");
        assert_eq!(event.preview.as_deref(), Some("completed"));
    }

    #[test]
    fn formats_read_result_with_path_and_range() {
        let input = serde_json::json!({"file_path": "/repo/crates/code-cli-tui/src/app.rs"});
        let summary = "1 | first\n2 | second\n[20 lines total, showing 1-2]";

        assert_eq!(
            format_tool_result_text("Read", summary, false, Some(&input)),
            format!(
                "read {} - lines 1-2 (20 total)",
                crate::tools_display::short_path("/repo/crates/code-cli-tui/src/app.rs")
            )
        );
    }

    #[test]
    fn formats_read_result_without_footer() {
        let input = serde_json::json!({"file_path": "src/app.rs"});
        let summary = "first\nsecond";

        assert_eq!(
            format_tool_result_text("Read", summary, false, Some(&input)),
            "read src/app.rs - 2 lines"
        );
    }

    #[test]
    fn parses_read_footer() {
        assert_eq!(
            parse_read_footer("body\n[123 lines total, showing 41-80]"),
            Some(ReadRange {
                total: 123,
                start: 41,
                end: 80,
            })
        );
    }

    #[test]
    fn formats_edit_result_as_applied_change() {
        let input = serde_json::json!({
            "file_path": "/repo/src/main.rs",
            "old_string": "old\nline",
            "new_string": "new\nline\nextra",
        });

        assert_eq!(
            format_tool_result_text("Edit", "ok", false, Some(&input)),
            format!(
                "applied - updated {} (+3 -2)",
                crate::tools_display::short_path("/repo/src/main.rs")
            )
        );
    }

    #[test]
    fn formats_write_result_as_saved_change() {
        let input = serde_json::json!({
            "file_path": "/repo/src/new.rs",
            "content": "fn main() {}\n",
        });

        assert_eq!(
            format_tool_result_text("Write", "ok", false, Some(&input)),
            format!(
                "saved - created {} (+1)",
                crate::tools_display::short_path("/repo/src/new.rs")
            )
        );
    }

    #[test]
    fn formats_bash_empty_output() {
        assert_eq!(
            format_tool_result_text("Bash", "", false, None),
            "ok - no output"
        );
    }

    #[test]
    fn formats_bash_multiline_output() {
        assert_eq!(
            format_tool_result_text("Bash", "\nfirst\nsecond", false, None),
            "ok - 3 lines: first"
        );
    }

    #[test]
    fn formats_graph_query_result_as_counts() {
        let summary = serde_json::json!({
            "nodes": [
                {"id": "AuthService::login", "file": "src/auth.rs"},
                {"id": "TokenStore::save", "file": "src/token.rs"}
            ],
            "edges": [
                {"source": "AuthService::login", "target": "TokenStore::save"}
            ]
        })
        .to_string();

        assert_eq!(
            format_tool_result_text("GraphQuery", &summary, false, None),
            "graph: 2 nodes, 2 files, 1 edges"
        );
    }

    #[test]
    fn formats_tool_specific_errors() {
        let input = serde_json::json!({"file_path": "/repo/src/main.rs"});

        assert_eq!(
            format_tool_result_text("Read", "missing", true, Some(&input)),
            format!(
                "failed to read {} - missing",
                crate::tools_display::short_path("/repo/src/main.rs")
            )
        );
        assert_eq!(
            format_tool_result_text("Bash", "exit 1", true, None),
            "failed - exit 1"
        );
    }
}
