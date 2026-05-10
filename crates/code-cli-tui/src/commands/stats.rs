//! `/stats` — surface session tool usage and graph efficiency to the user.
//!
//! Reads `app.session_tool_counts` (already persisted via the session save
//! path) and `app.grep_before_graph_in_turn` (anti-pattern counter) and
//! renders them as a system-message report. The data is the same as the
//! Workspace tab counters; the slash command exists so the user can see the
//! numbers explicitly and learn that the graph is being used.

use crate::*;

/// Maximum bar width in characters for the per-tool usage bar chart.
const BAR_WIDTH: usize = 24;

/// Handle the `/stats` command.
///
/// Pushes a system message containing tool-usage breakdown, edit count, and
/// Graph efficiency stats. No-op friendly: an empty session reports `—`.
pub(super) fn cmd_stats(app: &mut App) {
    let report = format_stats_report(&app.session_tool_counts, app.grep_before_graph_in_turn);
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: report,
    });
}

/// Build the multi-line `/stats` report. Pure function so it is easy to test.
pub(super) fn format_stats_report(counts: &[(String, u32)], grep_before_graph: u32) -> String {
    let mut out = String::new();
    out.push_str("code-cli session stats\n");
    out.push_str("─────────────────────\n");

    out.push_str("Tool usage:\n");
    if counts.is_empty() {
        out.push_str("  (no tool calls yet this session)\n");
    } else {
        let max = counts.iter().map(|(_, c)| *c).max().unwrap_or(1).max(1);
        let total: u32 = counts.iter().map(|(_, c)| *c).sum();
        let mut sorted: Vec<&(String, u32)> = counts.iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let name_width = sorted
            .iter()
            .map(|(n, _)| n.len())
            .max()
            .unwrap_or(4)
            .max(4);
        for (name, count) in &sorted {
            let bar_len = ((*count as usize * BAR_WIDTH) / max as usize).max(1);
            let bar: String = "█".repeat(bar_len);
            let pct = if total > 0 {
                (*count as f32 * 100.0) / total as f32
            } else {
                0.0
            };
            out.push_str(&format!(
                "  {name:<width$}  {count:>3}  {bar}  {pct:>4.0}%\n",
                name = name,
                count = count,
                bar = bar,
                pct = pct,
                width = name_width,
            ));
        }
    }

    out.push('\n');
    out.push_str("Graph efficiency:\n");
    let graph_calls = lookup_count(counts, "GraphQuery");
    let grep_calls = lookup_count(counts, "Grep");
    let lookup_total = graph_calls + grep_calls;
    if lookup_total == 0 {
        out.push_str("  (no symbol lookups yet)\n");
    } else {
        let pct = (graph_calls as f32 * 100.0) / lookup_total as f32;
        out.push_str(&format!(
            "  Symbol lookups via GraphQuery: {graph}/{total}  ({pct:.0}%)\n",
            graph = graph_calls,
            total = lookup_total,
            pct = pct,
        ));
    }
    out.push_str(&format!(
        "  Grep-before-Graph turns:       {grep_before_graph}  (lower is better)\n",
    ));

    out.push('\n');
    let edits = lookup_count(counts, "Edit") + lookup_count(counts, "Write");
    out.push_str(&format!(
        "Edits this session: {edits}  (use /undo, /undo-turn, /checkpoints)\n",
    ));

    out
}

fn lookup_count(counts: &[(String, u32)], name: &str) -> u32 {
    counts
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| *c)
        .unwrap_or(0)
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_session_reports_no_tool_calls() {
        let report = format_stats_report(&[], 0);
        assert!(report.contains("no tool calls yet"));
        assert!(report.contains("no symbol lookups yet"));
        assert!(report.contains("Edits this session: 0"));
    }

    #[test]
    fn graph_only_reports_full_efficiency() {
        let counts = vec![("GraphQuery".to_string(), 8u32), ("Read".to_string(), 3u32)];
        let report = format_stats_report(&counts, 0);
        assert!(report.contains("Symbol lookups via GraphQuery: 8/8"));
        assert!(report.contains("(100%)"));
    }

    #[test]
    fn mixed_grep_and_graph_reports_partial_efficiency() {
        let counts = vec![("GraphQuery".to_string(), 7u32), ("Grep".to_string(), 3u32)];
        let report = format_stats_report(&counts, 1);
        assert!(report.contains("Symbol lookups via GraphQuery: 7/10"));
        assert!(report.contains("(70%)"));
        assert!(report.contains("Grep-before-Graph turns:       1"));
    }

    #[test]
    fn edits_sums_edit_and_write() {
        let counts = vec![
            ("Edit".to_string(), 4u32),
            ("Write".to_string(), 2u32),
            ("Read".to_string(), 9u32),
        ];
        let report = format_stats_report(&counts, 0);
        assert!(report.contains("Edits this session: 6"));
    }

    #[test]
    fn tool_usage_sorted_descending_by_count() {
        let counts = vec![
            ("Read".to_string(), 3u32),
            ("Edit".to_string(), 7u32),
            ("Bash".to_string(), 1u32),
        ];
        let report = format_stats_report(&counts, 0);
        let edit_pos = report.find("Edit").expect("Edit row");
        let read_pos = report.find("Read").expect("Read row");
        let bash_pos = report.find("Bash").expect("Bash row");
        assert!(
            edit_pos < read_pos,
            "highest-count tool should appear first"
        );
        assert!(read_pos < bash_pos, "second-highest should appear second");
    }

    #[test]
    fn bar_length_scales_with_relative_count() {
        let counts = vec![("Edit".to_string(), 10u32), ("Bash".to_string(), 1u32)];
        let report = format_stats_report(&counts, 0);
        let edit_line = report.lines().find(|l| l.contains("Edit ")).unwrap();
        let bash_line = report.lines().find(|l| l.contains("Bash ")).unwrap();
        let edit_bar = edit_line.matches('█').count();
        let bash_bar = bash_line.matches('█').count();
        assert!(edit_bar > bash_bar, "larger count → longer bar");
        assert!(bash_bar >= 1, "minimum bar of one block for visibility");
    }
}
