//! Graph visibility section for the side-panel Context tab.
//!
//! This is intentionally a compact "radar" rather than a full graph viewer.
//! The graph differentiator only matters if the operator can see that the
//! agent used semantic code context before touching files.

use ratatui::text::Line;

use crate::{ActivityStatus, App, GraphActivity};

use super::widgets::{activity_item_line, dim_line, pair_line, push_header};

const PREVIEW_ROWS: usize = 3;

pub(super) fn push_graph_context(lines: &mut Vec<Line<'static>>, app: &App, width: usize) {
    lines.push(Line::default());
    push_header(lines, "Graph Context");
    let Some(latest) = app.workspace.graph_activity.last() else {
        lines.push(dim_line("no GraphQuery calls yet", width));
        lines.push(dim_line("tip: use semantic graph before Grep/Glob", width));
        return;
    };
    lines.push(activity_item_line(
        latest.status,
        "GraphQuery",
        &graph_counts(latest),
        None,
        width,
    ));
    lines.push(pair_line("query", &latest.query, width));
    if latest.preview.is_empty() {
        lines.push(dim_line("  no symbols surfaced yet", width));
    } else {
        for preview in latest.preview.iter().take(PREVIEW_ROWS) {
            lines.push(dim_line(&format!("  -> {preview}"), width));
        }
    }
    if graph_history_count(app) > 1 {
        lines.push(dim_line(
            &format!(
                "  {} recent graph lookups in this session",
                graph_history_count(app)
            ),
            width,
        ));
    }
}

fn graph_counts(graph: &GraphActivity) -> String {
    if graph.status == ActivityStatus::Running {
        return "searching semantic code graph".to_string();
    }
    if graph.status == ActivityStatus::Error {
        return graph
            .preview
            .first()
            .cloned()
            .unwrap_or_else(|| "query failed".to_string());
    }
    format!(
        "{} nodes / {} files / {} edges",
        graph.node_count, graph.file_count, graph.edge_count
    )
}

fn graph_history_count(app: &App) -> usize {
    app.workspace.graph_activity.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_counts_show_running_state_before_counts() {
        let graph = GraphActivity {
            tool_use_id: Some("g1".to_string()),
            query: "Engine".to_string(),
            status: ActivityStatus::Running,
            node_count: 0,
            edge_count: 0,
            file_count: 0,
            preview: Vec::new(),
        };

        assert_eq!(graph_counts(&graph), "searching semantic code graph");
    }

    #[test]
    fn graph_counts_show_success_rollup() {
        let graph = GraphActivity {
            tool_use_id: Some("g1".to_string()),
            query: "Engine".to_string(),
            status: ActivityStatus::Success,
            node_count: 3,
            edge_count: 2,
            file_count: 1,
            preview: vec!["Engine::submit".to_string()],
        };

        assert_eq!(graph_counts(&graph), "3 nodes / 1 files / 2 edges");
    }
}
