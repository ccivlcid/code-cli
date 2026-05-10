//! GraphQuery-specific workspace state helpers.
//!
//! The graph engine already returns machine-readable JSON. The TUI should
//! not make the user parse that blob mentally, so this module extracts a
//! small, stable rollup: query, node/edge/file counts, and a few preview
//! symbols. Keeping this here also prevents render code from knowing the
//! GraphQuery JSON schema.

use std::collections::BTreeSet;

use serde_json::Value;

use super::helpers::trim_vec_front;
use super::state::WorkspaceState;
use super::types::{ActivityStatus, GraphActivity};

const PREVIEW_LIMIT: usize = 4;
const PREVIEW_TEXT_LIMIT: usize = 80;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GraphResultSummary {
    pub(crate) node_count: usize,
    pub(crate) edge_count: usize,
    pub(crate) file_count: usize,
    pub(crate) preview: Vec<String>,
    pub(crate) fallback: Option<String>,
}

pub(super) fn graph_activity_from_start(tool_use_id: &str, input: &Value) -> GraphActivity {
    GraphActivity {
        tool_use_id: Some(tool_use_id.to_string()),
        query: graph_query_from_input(input),
        status: ActivityStatus::Running,
        node_count: 0,
        edge_count: 0,
        file_count: 0,
        preview: Vec::new(),
    }
}

pub(super) fn apply_graph_result(
    activity: &mut GraphActivity,
    summary: &str,
    is_error: bool,
    input: Option<&Value>,
) {
    if let Some(input) = input {
        activity.query = graph_query_from_input(input);
    }
    activity.status = if is_error {
        ActivityStatus::Error
    } else {
        ActivityStatus::Success
    };
    if is_error {
        activity.preview = first_text_line(summary).into_iter().collect();
        return;
    }
    let parsed = summarize_graph_result(summary);
    activity.node_count = parsed.node_count;
    activity.edge_count = parsed.edge_count;
    activity.file_count = parsed.file_count;
    activity.preview = parsed
        .preview
        .into_iter()
        .chain(parsed.fallback)
        .take(PREVIEW_LIMIT)
        .collect();
}

pub(super) fn trim_graph_activity(items: &mut Vec<GraphActivity>, max_len: usize) {
    trim_vec_front(items, max_len);
}

impl WorkspaceState {
    pub(super) fn record_graph_result(
        &mut self,
        tool_use_id: Option<&str>,
        summary: &str,
        is_error: bool,
        input: Option<&Value>,
    ) {
        if let Some(tool_use_id) = tool_use_id
            && let Some(graph) = self
                .graph_activity
                .iter_mut()
                .rev()
                .find(|graph| graph.tool_use_id.as_deref() == Some(tool_use_id))
        {
            apply_graph_result(graph, summary, is_error, input);
            return;
        }
        if let Some(graph) = self
            .graph_activity
            .iter_mut()
            .rev()
            .find(|graph| graph.status == ActivityStatus::Running)
        {
            apply_graph_result(graph, summary, is_error, input);
        }
    }
}

pub(crate) fn format_graph_result_text(summary: &str) -> String {
    let parsed = summarize_graph_result(summary);
    if parsed.node_count == 0 && parsed.edge_count == 0 && parsed.file_count == 0 {
        return parsed
            .fallback
            .unwrap_or_else(|| "graph: no matches".to_string());
    }
    format!(
        "graph: {} nodes, {} files, {} edges",
        parsed.node_count, parsed.file_count, parsed.edge_count
    )
}

pub(crate) fn summarize_graph_result(summary: &str) -> GraphResultSummary {
    let Ok(value) = serde_json::from_str::<Value>(summary) else {
        return GraphResultSummary {
            fallback: first_text_line(summary),
            ..GraphResultSummary::default()
        };
    };
    let mut acc = GraphAccumulator::default();
    if let Some(nodes) = value.get("nodes").and_then(Value::as_array) {
        acc.node_count = nodes.len();
        for node in nodes {
            acc.visit_node(node);
        }
        acc.edge_count = value
            .get("edges")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        return acc.finish();
    }
    if let Some(rows) = value.as_array() {
        for row in rows {
            if let Some(node) = row.get("node") {
                acc.visit_node(node);
            }
            if let Some(edges) = row.get("edges_out").and_then(Value::as_array) {
                acc.edge_count = acc.edge_count.saturating_add(edges.len());
                for edge in edges {
                    if let Some(target) = edge.get("target_node") {
                        acc.visit_node(target);
                    }
                }
            }
        }
        acc.node_count = acc.unique_nodes.len().max(rows.len());
        return acc.finish();
    }
    GraphResultSummary {
        fallback: first_text_line(summary),
        ..GraphResultSummary::default()
    }
}

fn graph_query_from_input(input: &Value) -> String {
    input
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .unwrap_or("graph query")
        .to_string()
}

#[derive(Default)]
struct GraphAccumulator {
    unique_nodes: BTreeSet<String>,
    files: BTreeSet<String>,
    preview: Vec<String>,
    node_count: usize,
    edge_count: usize,
}

impl GraphAccumulator {
    fn visit_node(&mut self, node: &Value) {
        if let Some(id) = node_string_field(node, "id").or_else(|| node_string_field(node, "name"))
        {
            self.unique_nodes.insert(id);
        }
        if let Some(file) = node_string_field(node, "file") {
            self.files.insert(file);
        }
        if let Some(label) = graph_node_label(node)
            && !self.preview.iter().any(|item| item == &label)
            && self.preview.len() < PREVIEW_LIMIT
        {
            self.preview.push(label);
        }
    }

    fn finish(mut self) -> GraphResultSummary {
        if self.node_count == 0 {
            self.node_count = self.unique_nodes.len();
        }
        GraphResultSummary {
            node_count: self.node_count,
            edge_count: self.edge_count,
            file_count: self.files.len(),
            preview: self.preview,
            fallback: None,
        }
    }
}

fn graph_node_label(node: &Value) -> Option<String> {
    node_string_field(node, "signature")
        .or_else(|| node_string_field(node, "id"))
        .or_else(|| node_string_field(node, "name"))
        .or_else(|| node_string_field(node, "file"))
        .map(|label| code_cli_core::compaction::truncate_utf8(&label, PREVIEW_TEXT_LIMIT))
}

fn node_string_field(node: &Value, field: &str) -> Option<String> {
    node.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

fn first_text_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| code_cli_core::compaction::truncate_utf8(line, PREVIEW_TEXT_LIMIT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summarizes_flat_graph_query_json() {
        let summary = json!({
            "nodes": [
                {"id": "AuthService::login", "file": "src/auth.rs"},
                {"id": "TokenStore::save", "file": "src/token.rs"}
            ],
            "edges": [
                {"source": "AuthService::login", "target": "TokenStore::save"}
            ]
        })
        .to_string();

        let parsed = summarize_graph_result(&summary);

        assert_eq!(parsed.node_count, 2);
        assert_eq!(parsed.edge_count, 1);
        assert_eq!(parsed.file_count, 2);
        assert_eq!(parsed.preview[0], "AuthService::login");
    }

    #[test]
    fn summarizes_traversal_graph_query_json() {
        let summary = json!([
            {
                "node": {"id": "Engine::submit", "file": "src/engine.rs"},
                "edges_out": [
                    {
                        "relation": "calls",
                        "target_id": "run_turn_loop",
                        "target_node": {"id": "run_turn_loop", "file": "src/query.rs"}
                    }
                ]
            }
        ])
        .to_string();

        let parsed = summarize_graph_result(&summary);

        assert_eq!(parsed.node_count, 2);
        assert_eq!(parsed.edge_count, 1);
        assert_eq!(parsed.file_count, 2);
        assert_eq!(
            format_graph_result_text(&summary),
            "graph: 2 nodes, 2 files, 1 edges"
        );
    }

    #[test]
    fn falls_back_for_non_json_graph_output() {
        let parsed = summarize_graph_result("No symbols found matching query: unknown");

        assert_eq!(parsed.node_count, 0);
        assert_eq!(
            parsed.fallback.as_deref(),
            Some("No symbols found matching query: unknown")
        );
    }
}
