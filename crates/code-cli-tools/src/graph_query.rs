//! `GraphQueryTool`: model-callable graph index query tool.
//!
//! PREFER THIS over Grep or Glob when looking for a specific Rust symbol or a
//! policy doc. GraphQuery returns the exact definition site or doc with one hop
//! of related context, while Grep returns every textual mention.

use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use code_cli_index::GraphHandle;

use crate::traits::{Tool, ToolContext, ToolResult};

// Input schema

#[derive(Debug, Deserialize)]
struct GraphQueryInput {
    query: String,
    #[serde(default)]
    kinds: Vec<String>,
    #[serde(default)]
    edge_traversal: u8,
    #[serde(default = "default_limit")]
    limit: usize,
    /// Edge traversal direction: `outbound` (default), `inbound`, or `both`.
    #[serde(default)]
    direction: Option<String>,
}

fn default_limit() -> usize {
    20
}

fn parse_direction(s: Option<&str>) -> code_cli_index::graph::Direction {
    use code_cli_index::graph::Direction;
    match s.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("inbound") => Direction::Inbound,
        Some("both") => Direction::Both,
        // None / "outbound" / unrecognised: safe outbound default.
        _ => Direction::Outbound,
    }
}

// Tool implementation

/// Tool that queries the RAG graph index for symbols and policy docs.
pub struct GraphQueryTool {
    handle: Arc<GraphHandle>,
}

impl GraphQueryTool {
    /// Create a new tool backed by the given graph handle.
    pub fn new(handle: Arc<GraphHandle>) -> Self {
        Self { handle }
    }
}

#[async_trait]
impl Tool for GraphQueryTool {
    fn name(&self) -> &str {
        "GraphQuery"
    }

    fn description(&self) -> &str {
        "Returns Rust symbols (functions, structs, enums, traits, impls, modules, \
type aliases, constants, statics) AND policy/wiki documents matching a \
query, with their edges (implements_trait, imports_from, governs, \
depends_on, implements_spec_in, calls). PREFER THIS over Grep or Glob when \
looking for a specific Rust symbol or a policy doc. GraphQuery returns the \
exact definition site or doc with one hop of related context, while Grep \
returns every textual mention.\n\
Example queries (each is a clear win over Grep):\n\
  - \"Where is Engine::submit defined?\" => query='Engine::submit', kinds=['fn','impl'] returns the definition site directly.\n\
  - \"What imports or trait impls surround Session?\" => query='Session', edge_traversal=1 returns import / implements_trait neighbors.\n\
  - \"What does the Tool trait connect to?\" => query='Tool', kinds=['trait'], edge_traversal=1 returns the trait + its imports_from / implements_trait neighborhood.\n\
  - \"What does run_turn_loop call into?\" => query='run_turn_loop', edge_traversal=1, direction='outbound' (default) returns its outbound `calls` edges.\n\
  - \"Who calls Engine::submit?\" => query='Engine::submit', edge_traversal=1, direction='inbound' returns each caller via the reverse `calls` index (when LSP-backed enrichment is enabled).\n\
Input: { query: 'name or prefix or Engine*', kinds?: ['fn','struct',...,'policy','pattern'], edge_traversal?: 0|1, direction?: 'outbound'|'inbound'|'both' (default 'outbound'), limit?: 1-100 (default 20) }\n\
Output: { nodes: [{ id, kind, file, line?, signature?, tags, summary? }], edges: [{ source, target, relation }] }"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Symbol name, prefix, or keyword to search for."
                },
                "kinds": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Optional filter: fn, struct, enum, trait, impl, mod, type, const, static, policy, pattern."
                },
                "edge_traversal": {
                    "type": "integer",
                    "description": "Hop depth for edge traversal (0 = nodes only, 1 = one hop). Default 0.",
                    "default": 0
                },
                "direction": {
                    "type": "string",
                    "enum": ["outbound", "inbound", "both"],
                    "description": "Edge direction when edge_traversal >= 1. 'outbound' = neighbours the queried node points at; 'inbound' = neighbours that point at the queried node (e.g. callers). Default 'outbound'.",
                    "default": "outbound"
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum results to return (1-100, default 20).",
                    "default": 20
                }
            },
            "required": ["query"]
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    async fn call(&self, input: Value, _ctx: &ToolContext) -> ToolResult {
        let parsed: GraphQueryInput = match serde_json::from_value(input) {
            Ok(v) => v,
            Err(e) => return ToolResult::error(format!("Invalid input: {}", e)),
        };
        if parsed.query.trim().is_empty() {
            return ToolResult::error("query must not be empty");
        }
        let graph = match self.load_graph().await {
            Ok(g) => g,
            Err(r) => return r,
        };
        if graph.is_empty() {
            return ToolResult::text(
                "This workspace contains no Rust source files and no wiki documents. \
GraphQuery has no data to return.",
            );
        }
        let kind_filter = parse_kind_filter(&parsed.kinds);
        let results = graph.find(&parsed.query, &kind_filter, parsed.limit);
        if results.is_empty() {
            return ToolResult::text(format!(
                "No symbols or documents found matching '{}'.",
                parsed.query
            ));
        }
        let output = if parsed.edge_traversal >= 1 {
            let direction = parse_direction(parsed.direction.as_deref());
            build_traversal_output(&graph, &results, direction)
        } else {
            build_flat_output(&results)
        };
        ToolResult::text(serde_json::to_string_pretty(&output).unwrap_or_default())
    }
}

impl GraphQueryTool {
    /// Load (or await) the graph, returning `Err(ToolResult)` on transient failure.
    async fn load_graph(&self) -> Result<std::sync::Arc<code_cli_index::Graph>, ToolResult> {
        let (gen_before, _) = self.handle.snapshot().await;
        let graph = match self.handle.ensure().await {
            Ok(g) => g,
            Err(code_cli_index::IndexError::Cancelled)
            | Err(code_cli_index::IndexError::WorkspaceChanged) => {
                return Err(ToolResult::text("Workspace changed during query, retry."));
            }
            Err(e) => return Err(ToolResult::error(format!("Graph index error: {}", e))),
        };
        let (gen_after, _) = self.handle.snapshot().await;
        if gen_after != gen_before {
            return Err(ToolResult::text("Workspace changed during query, retry."));
        }
        Ok(graph)
    }
}

// Output builders

// Node to JSON serialisation helpers

fn code_node_json(n: &code_cli_index::CodeNode) -> Value {
    json!({
        "id": n.id, "kind": format!("{:?}", n.kind),
        "file": n.path, "line": n.line,
        "signature": n.signature, "tags": n.tags,
    })
}

fn policy_node_json(n: &code_cli_index::PolicyNode) -> Value {
    json!({
        "id": n.id, "kind": format!("{:?}", n.kind),
        "file": n.path, "tags": n.tags, "summary": n.summary,
    })
}

fn find_result_to_json(result: &code_cli_index::graph::FindResult<'_>) -> (String, Value) {
    match result {
        code_cli_index::graph::FindResult::Code(n) => (n.id.clone(), code_node_json(n)),
        code_cli_index::graph::FindResult::Policy(n) => (n.id.clone(), policy_node_json(n)),
    }
}

fn node_ref_to_json(node_ref: &code_cli_index::NodeRef<'_>) -> Value {
    match node_ref {
        code_cli_index::NodeRef::Code(n) => code_node_json(n),
        code_cli_index::NodeRef::Policy(n) => policy_node_json(n),
    }
}

/// Build flat `{ nodes, edges }` output (edge_traversal = 0).
fn build_flat_output(results: &[code_cli_index::graph::FindResult<'_>]) -> Value {
    let mut nodes_json: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for result in results {
        let (id, node_json) = find_result_to_json(result);
        if seen.insert(id) {
            nodes_json.push(node_json);
        }
    }
    json!({ "nodes": nodes_json, "edges": [] })
}

/// Build cross-kind traversal output (edge_traversal >= 1).
///
/// Shape: `[{ node: {...}, edges_out: [{ relation, target_id, target_node: {...} }] }]`
///
/// `target_id` and `target_node` always describe the **neighbour** end of the
/// edge: for outbound results that's the edge's target; for inbound results
/// it's the edge's source (the caller / importer / implementor side). The
/// model can disambiguate via the surrounding query's `direction` field.
fn build_traversal_output(
    graph: &code_cli_index::Graph,
    results: &[code_cli_index::graph::FindResult<'_>],
    direction: code_cli_index::graph::Direction,
) -> Value {
    use code_cli_index::graph::Direction;
    let mut items: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for result in results {
        let (node_id, node_json) = find_result_to_json(result);
        if !seen.insert(node_id.clone()) {
            continue;
        }
        let edges_out: Vec<Value> = graph
            .bfs_one_hop_directed(&node_id, direction, None)
            .into_iter()
            .map(|(edge, neighbour_ref)| {
                // For outbound, neighbour == edge.target. For inbound,
                // neighbour == edge.source. Use the NodeRef's id so the JSON
                // is unambiguous regardless of direction.
                let neighbour_id = neighbour_ref.id().to_string();
                json!({
                    "relation": format!("{:?}", edge.relation),
                    "target_id": neighbour_id,
                    "target_node": node_ref_to_json(&neighbour_ref),
                })
            })
            .collect();
        let direction_label = match direction {
            Direction::Outbound => "outbound",
            Direction::Inbound => "inbound",
            Direction::Both => "both",
        };
        items.push(json!({
            "node": node_json,
            "direction": direction_label,
            "edges_out": edges_out,
        }));
    }

    Value::Array(items)
}

// Helpers

fn parse_kind_filter(kinds: &[String]) -> Vec<code_cli_index::NodeKind> {
    if kinds.is_empty() {
        return Vec::new();
    }
    kinds
        .iter()
        .filter_map(|k| match k.as_str() {
            "fn" | "function" => Some(code_cli_index::NodeKind::Code(code_cli_index::CodeKind::Fn)),
            "struct" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Struct,
            )),
            "enum" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Enum,
            )),
            "trait" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Trait,
            )),
            "impl" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Impl,
            )),
            "mod" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Mod,
            )),
            "type" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::TypeAlias,
            )),
            "const" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Const,
            )),
            "static" => Some(code_cli_index::NodeKind::Code(
                code_cli_index::CodeKind::Static,
            )),
            "policy" | "policy_doc" => Some(code_cli_index::NodeKind::Doc(
                code_cli_index::DocKind::PolicyDoc,
            )),
            "pattern" | "pattern_doc" => Some(code_cli_index::NodeKind::Doc(
                code_cli_index::DocKind::PatternDoc,
            )),
            _ => None,
        })
        .collect()
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::PermissionMode;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn make_ctx(cwd: PathBuf) -> ToolContext {
        ToolContext {
            cwd,
            session_id: "test-session".to_string(),
            permission_mode: PermissionMode::Default,
            session_allowed: vec![],
            disabled_tools: vec![],
            allowed_tools: None,
            read_files: vec![],
            turn_id: None,
            approval_mode: crate::permissions::ApprovalMode::Off,
            progress: None,
            permission_tx: None,
            ask_user_tx: None,
        }
    }

    #[test]
    fn tool_metadata() {
        let dir = TempDir::new().unwrap();
        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let tool = GraphQueryTool::new(handle);
        assert!(tool.is_read_only());
        assert!(tool.is_concurrency_safe());
        assert_eq!(tool.name(), "GraphQuery");
    }

    #[test]
    fn tool_description_steers_model() {
        let dir = TempDir::new().unwrap();
        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let tool = GraphQueryTool::new(handle);
        let desc = tool.description();
        assert!(
            desc.contains("PREFER THIS over Grep"),
            "description must contain 'PREFER THIS over Grep'"
        );
        assert!(
            desc.contains("GraphQuery returns the exact definition site"),
            "description must steer toward exact definition lookup"
        );
    }

    #[test]
    fn auto_allow_in_accept_edits_mode() {
        // Concrete assertion that permissions.rs AcceptEdits list contains "GraphQuery".
        use crate::permissions::should_auto_allow;
        use crate::traits::PermissionMode;
        assert!(
            should_auto_allow("GraphQuery", true, PermissionMode::AcceptEdits),
            "GraphQuery must be auto-allowed in AcceptEdits mode"
        );
    }

    #[tokio::test]
    async fn cwd_mismatch_transient() {
        let dir = TempDir::new().unwrap();
        let dir2 = TempDir::new().unwrap();
        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));

        // Bump the generation to simulate a cwd change mid-query.
        handle
            .bump_generation_and_set_root(dir2.path().to_path_buf())
            .await;

        // Verify generation counter incremented.
        let (generation, _) = handle.snapshot().await;
        assert!(generation > 0, "generation must be > 0 after bump");
    }

    #[tokio::test]
    async fn empty_query_returns_error() {
        let dir = TempDir::new().unwrap();
        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let tool = GraphQueryTool::new(handle);
        let ctx = make_ctx(dir.path().to_path_buf());
        let result = tool.call(json!({"query": ""}), &ctx).await;
        assert!(result.is_error());
    }

    /// Once the graph is enriched with `Relation::Calls` edges (PR3), a
    /// `GraphQuery` with `edge_traversal: 1` on the callee must surface the
    /// caller through an `edges_out` entry whose relation is `Calls`. This is
    /// the user-visible payoff of the enrichment pipeline.
    #[tokio::test]
    async fn traversal_output_includes_calls_edge() {
        use async_trait::async_trait;
        use code_cli_index::lsp_calls::{RefLocation, ReferenceProvider};
        use std::path::Path;
        use std::sync::Mutex;

        struct StaticProvider {
            map: Mutex<std::collections::HashMap<(std::path::PathBuf, u32), Vec<RefLocation>>>,
        }

        #[async_trait]
        impl ReferenceProvider for StaticProvider {
            async fn references(&self, file: &Path, line: u32, _col: u32) -> Vec<RefLocation> {
                self.map
                    .lock()
                    .unwrap()
                    .get(&(file.to_path_buf(), line))
                    .cloned()
                    .unwrap_or_default()
            }
        }

        // Two top-level fns: callee at line 1, caller at line 2 referencing it.
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("lib.rs"),
            "pub fn callee() {}\npub fn caller() { /* uses callee */ }\n",
        )
        .unwrap();

        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let _ = handle.ensure().await.unwrap();

        let map = std::collections::HashMap::from([(
            (dir.path().join("src/lib.rs"), 1u32),
            vec![RefLocation {
                file: dir.path().join("src/lib.rs"),
                line: 2,
                col: 0,
            }],
        )]);
        let provider: Arc<dyn ReferenceProvider> = Arc::new(StaticProvider {
            map: Mutex::new(map),
        });
        let _ = handle.enrich_with_calls(provider).await.unwrap();

        // BFS in `Graph::bfs_one_hop` walks **outbound** edges from the queried
        // node. To surface a `Calls` edge we therefore query the caller side
        // (caller => callee). The reverse direction ("who calls callee") is the
        // user-facing question that v2.1 should add via a reverse index; for
        // now PR4 only verifies the edge survives the GraphQuery JSON
        // serialisation.
        let tool = GraphQueryTool::new(handle);
        let ctx = make_ctx(dir.path().to_path_buf());
        let result = tool
            .call(json!({"query": "caller", "edge_traversal": 1}), &ctx)
            .await;

        let text = match &result.output {
            crate::traits::ToolOutput::Text(s) => s.clone(),
            crate::traits::ToolOutput::Error(e) => panic!("tool call must succeed; got error: {e}"),
        };
        let parsed: Value = serde_json::from_str(&text)
            .unwrap_or_else(|_| panic!("traversal output must be valid JSON; got: {text}"));
        let items = parsed.as_array().expect("traversal output is a JSON array");
        let has_calls_edge = items.iter().any(|item| {
            item.get("edges_out")
                .and_then(|e| e.as_array())
                .is_some_and(|edges| {
                    edges
                        .iter()
                        .any(|e| e.get("relation").and_then(Value::as_str) == Some("Calls"))
                })
        });
        assert!(
            has_calls_edge,
            "GraphQuery edge_traversal output must include a Calls edge after enrichment; got: {text}"
        );
    }

    /// PR5: end-to-end reverse caller lookup. Build a graph with `caller`
    /// invoking `callee`, enrich it through the LSP pipeline (mocked), then
    /// query the callee with `direction: 'inbound'` and assert the JSON
    /// output names the caller as the neighbour on a `Calls` edge.
    #[tokio::test]
    async fn inbound_direction_surfaces_caller() {
        use async_trait::async_trait;
        use code_cli_index::lsp_calls::{RefLocation, ReferenceProvider};
        use std::path::Path;
        use std::sync::Mutex;

        struct StaticProvider {
            map: Mutex<std::collections::HashMap<(std::path::PathBuf, u32), Vec<RefLocation>>>,
        }

        #[async_trait]
        impl ReferenceProvider for StaticProvider {
            async fn references(&self, file: &Path, line: u32, _col: u32) -> Vec<RefLocation> {
                self.map
                    .lock()
                    .unwrap()
                    .get(&(file.to_path_buf(), line))
                    .cloned()
                    .unwrap_or_default()
            }
        }

        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("lib.rs"),
            "pub fn callee() {}\npub fn caller() { /* uses callee */ }\n",
        )
        .unwrap();

        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let _ = handle.ensure().await.unwrap();

        let map = std::collections::HashMap::from([(
            (dir.path().join("src/lib.rs"), 1u32),
            vec![RefLocation {
                file: dir.path().join("src/lib.rs"),
                line: 2,
                col: 0,
            }],
        )]);
        let provider: Arc<dyn ReferenceProvider> = Arc::new(StaticProvider {
            map: Mutex::new(map),
        });
        let _ = handle.enrich_with_calls(provider).await.unwrap();

        let tool = GraphQueryTool::new(handle);
        let ctx = make_ctx(dir.path().to_path_buf());
        let result = tool
            .call(
                json!({
                    "query": "callee",
                    "edge_traversal": 1,
                    "direction": "inbound",
                }),
                &ctx,
            )
            .await;

        let text = match &result.output {
            crate::traits::ToolOutput::Text(s) => s.clone(),
            crate::traits::ToolOutput::Error(e) => {
                panic!("inbound query must succeed; got error: {e}")
            }
        };
        let parsed: Value = serde_json::from_str(&text)
            .unwrap_or_else(|_| panic!("inbound output must be JSON; got: {text}"));
        let items = parsed.as_array().expect("inbound output is an array");
        let item = items
            .iter()
            .find(|i| {
                i.get("node")
                    .and_then(|n| n.get("id"))
                    .and_then(Value::as_str)
                    == Some("src::lib::callee")
            })
            .expect("output must contain the callee item");
        assert_eq!(
            item.get("direction").and_then(Value::as_str),
            Some("inbound"),
            "item must report direction=inbound"
        );
        let edges = item
            .get("edges_out")
            .and_then(Value::as_array)
            .expect("edges_out is an array");
        let caller_edge = edges
            .iter()
            .find(|e| e.get("relation").and_then(Value::as_str) == Some("Calls"))
            .expect("inbound result must contain a Calls edge");
        assert_eq!(
            caller_edge.get("target_id").and_then(Value::as_str),
            Some("src::lib::caller"),
            "inbound Calls edge's neighbour must be the caller"
        );
    }
}
