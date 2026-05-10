//! Post-build call-graph enrichment.
//!
//! v1 of the RAG graph populates `imports_from` and `implements_trait` edges
//! at parse time. v2 adds `Relation::Calls` (caller → callee) on top of an
//! existing graph by asking an external [`ReferenceProvider`] (LSP
//! `textDocument/references` in production) for each function definition's
//! references and then resolving the *enclosing* function for each reference
//! site.
//!
//! This module is provider-agnostic on purpose:
//! - `code-cli-index` defines the [`ReferenceProvider`] trait + the enrichment
//!   algorithm.
//! - `code-cli-tools` (the LSP-owning crate) supplies the production implementation
//!   that wraps `LspManager`. That keeps the workspace dependency direction
//!   intact (`code-cli-index ← code-cli-tools`).
//!
//! ## Caller resolution heuristic
//!
//! The graph stores function definitions but not their *end* line. To map a
//! reference at `(file, line)` back to its enclosing function we pick the `Fn`
//! node in the same file with the largest definition line that is `≤ line`.
//! This matches the common case (top-level functions) and is conservative for
//! nested items: a reference inside a nested `fn` whose parent we miss simply
//! attributes the call to the outer function — wrong-but-bounded, never
//! out-of-file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::graph::Graph;
use crate::types::{CodeKind, Edge, Relation};

/// One reference location returned by a [`ReferenceProvider`].
///
/// Lines are 1-based. Columns are unused by the resolver but kept for symmetry
/// with the LSP `Position` type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefLocation {
    /// Absolute path of the file containing the reference.
    pub file: PathBuf,
    /// 1-based line number of the reference.
    pub line: u32,
    /// 0-based column. Currently unused by `enrich_calls`; kept for API
    /// symmetry with LSP positions.
    pub col: u32,
}

/// Source of cross-file references used to populate `Relation::Calls` edges.
///
/// Production impls call out to a language server. Tests use a hand-built
/// in-memory map keyed by `(file, line)`.
#[async_trait]
pub trait ReferenceProvider: Send + Sync {
    /// Return every reference to the symbol defined at `(file, line, col)`.
    ///
    /// The implementation may return the definition site itself; `enrich_calls`
    /// drops self-references during resolution.
    async fn references(&self, file: &Path, line: u32, col: u32) -> Vec<RefLocation>;
}

/// Walk every `Fn` node in `graph`, ask `provider` for references, resolve each
/// reference's enclosing function, and add `Relation::Calls` edges from caller
/// to callee. Returns the number of new edges materialised (after the graph's
/// own dedupe in `attach_code_edge`).
///
/// `root` is the workspace root used to resolve `CodeNode.path` (relative)
/// against the absolute paths returned by the provider.
pub async fn enrich_calls(
    graph: &mut Graph,
    provider: &dyn ReferenceProvider,
    root: &Path,
) -> usize {
    let by_file = collect_fn_nodes_by_file(graph);
    if by_file.is_empty() {
        return 0;
    }

    // Phase 1 — gather (caller_id, callee_id) pairs without holding a graph
    // borrow across `.await`.
    let mut pairs: Vec<(String, String)> = Vec::new();
    let fn_targets: Vec<(String, PathBuf, u32)> = graph
        .all_code_nodes()
        .filter(|n| n.kind == CodeKind::Fn)
        .map(|n| {
            (
                n.id.clone(),
                root.join(&n.path),
                u32::try_from(n.line).unwrap_or(u32::MAX),
            )
        })
        .collect();

    for (callee_id, abs_path, def_line) in fn_targets {
        let refs = provider.references(&abs_path, def_line, 0).await;
        for r in refs {
            if let Some(rel) = relative_path(&r.file, root) {
                if let Some(caller_id) = resolve_caller(&by_file, &rel, r.line) {
                    if caller_id != callee_id {
                        pairs.push((caller_id, callee_id.clone()));
                    }
                }
            }
        }
    }

    // Phase 2 — attach edges through the graph's own deduping helper.
    let edges = pairs
        .into_iter()
        .map(|(caller, callee)| Edge {
            source: caller,
            target: callee,
            relation: Relation::Calls,
        })
        .collect::<Vec<_>>();

    let added = edges.len();
    graph.insert_code_edges(edges);
    added
}

/// `(rel_path → [(line_1based, fn_node_id), ...] sorted asc by line)`.
type FunctionsByFile = HashMap<String, Vec<(u32, String)>>;

fn collect_fn_nodes_by_file(graph: &Graph) -> FunctionsByFile {
    let mut by_file: FunctionsByFile = HashMap::new();
    for node in graph.all_code_nodes() {
        if node.kind != CodeKind::Fn {
            continue;
        }
        let line = u32::try_from(node.line).unwrap_or(u32::MAX);
        by_file
            .entry(node.path.clone())
            .or_default()
            .push((line, node.id.clone()));
    }
    for fns in by_file.values_mut() {
        fns.sort_by_key(|(line, _)| *line);
    }
    by_file
}

/// Pick the function whose definition line is the largest line `≤ ref_line`
/// in the same file. Returns the matched function's node id.
fn resolve_caller(by_file: &FunctionsByFile, rel_path: &str, ref_line: u32) -> Option<String> {
    let fns = by_file.get(rel_path)?;
    // partition_point gives the count of elements with `line ≤ ref_line`.
    let idx = fns.partition_point(|(line, _)| *line <= ref_line);
    if idx == 0 {
        // ref_line precedes the first function in this file — drop.
        return None;
    }
    Some(fns[idx - 1].1.clone())
}

/// Strip `root` prefix and normalise to forward slashes so it matches the
/// `CodeNode.path` field shape used everywhere else. Thin wrapper around the
/// shared [`crate::path::to_canonical_rel`] for site-local clarity.
fn relative_path(abs: &Path, root: &Path) -> Option<String> {
    crate::path::to_canonical_rel(abs, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CodeKind, CodeNode, Visibility};
    use std::sync::Mutex;

    /// Hand-built reference map keyed by `(file, definition_line)` so tests
    /// can express "this fn is referenced at these sites" inline.
    struct MockReferenceProvider {
        by_def: Mutex<HashMap<(PathBuf, u32), Vec<RefLocation>>>,
    }

    impl MockReferenceProvider {
        fn new() -> Self {
            Self {
                by_def: Mutex::new(HashMap::new()),
            }
        }

        fn add(&self, file: PathBuf, def_line: u32, refs: Vec<RefLocation>) {
            self.by_def.lock().unwrap().insert((file, def_line), refs);
        }
    }

    #[async_trait]
    impl ReferenceProvider for MockReferenceProvider {
        async fn references(&self, file: &Path, line: u32, _col: u32) -> Vec<RefLocation> {
            self.by_def
                .lock()
                .unwrap()
                .get(&(file.to_path_buf(), line))
                .cloned()
                .unwrap_or_default()
        }
    }

    fn fn_node(id: &str, name: &str, rel_path: &str, line: usize) -> CodeNode {
        CodeNode {
            id: id.to_string(),
            name: name.to_string(),
            parent_module: rel_path.replace('/', "::"),
            kind: CodeKind::Fn,
            path: rel_path.to_string(),
            line,
            signature: format!("fn {name}()"),
            visibility: Visibility::Public,
            tags: vec![],
            edges: vec![],
        }
    }

    #[test]
    fn resolve_caller_picks_largest_fn_def_at_or_before_ref_line() {
        let mut by_file: FunctionsByFile = HashMap::new();
        by_file.insert(
            "src/lib.rs".to_string(),
            vec![
                (10, "m::a".to_string()),
                (30, "m::b".to_string()),
                (60, "m::c".to_string()),
            ],
        );

        // ref inside `b` (def 30, next def 60).
        assert_eq!(
            resolve_caller(&by_file, "src/lib.rs", 45).as_deref(),
            Some("m::b")
        );
        // ref on `c`'s definition line itself.
        assert_eq!(
            resolve_caller(&by_file, "src/lib.rs", 60).as_deref(),
            Some("m::c")
        );
        // ref before any function — returns None (e.g. a top-of-file `use`).
        assert_eq!(resolve_caller(&by_file, "src/lib.rs", 5), None);
        // unknown file — returns None.
        assert_eq!(resolve_caller(&by_file, "src/other.rs", 50), None);
    }

    #[tokio::test]
    async fn enrich_calls_adds_caller_to_callee_edge() {
        let root = PathBuf::from("/repo");
        let mut graph = Graph::new();
        graph.insert_code_node(fn_node("m::callee", "callee", "src/lib.rs", 5));
        graph.insert_code_node(fn_node("m::caller", "caller", "src/lib.rs", 20));

        let mock = MockReferenceProvider::new();
        // `callee` (defined at line 5) is referenced at line 25 — inside `caller`.
        mock.add(
            root.join("src/lib.rs"),
            5,
            vec![RefLocation {
                file: root.join("src/lib.rs"),
                line: 25,
                col: 0,
            }],
        );
        // `caller` (line 20) has no callers.
        mock.add(root.join("src/lib.rs"), 20, vec![]);

        let added = enrich_calls(&mut graph, &mock, &root).await;
        assert_eq!(added, 1);

        let caller = graph.get_code_node("m::caller").unwrap();
        let calls: Vec<&Edge> = caller
            .edges
            .iter()
            .filter(|e| e.relation == Relation::Calls)
            .collect();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].target, "m::callee");
    }

    #[tokio::test]
    async fn enrich_calls_drops_self_reference_at_definition_site() {
        let root = PathBuf::from("/repo");
        let mut graph = Graph::new();
        graph.insert_code_node(fn_node("m::self_ref", "self_ref", "src/lib.rs", 10));

        let mock = MockReferenceProvider::new();
        // The definition site itself is sometimes returned by LSP; drop it.
        mock.add(
            root.join("src/lib.rs"),
            10,
            vec![RefLocation {
                file: root.join("src/lib.rs"),
                line: 10,
                col: 0,
            }],
        );

        let added = enrich_calls(&mut graph, &mock, &root).await;
        assert_eq!(added, 0);
    }

    #[tokio::test]
    async fn enrich_calls_dedupes_repeated_calls_to_same_callee() {
        let root = PathBuf::from("/repo");
        let mut graph = Graph::new();
        graph.insert_code_node(fn_node("m::callee", "callee", "src/lib.rs", 5));
        graph.insert_code_node(fn_node("m::caller", "caller", "src/lib.rs", 20));

        let mock = MockReferenceProvider::new();
        // Two reference sites both inside `caller`.
        mock.add(
            root.join("src/lib.rs"),
            5,
            vec![
                RefLocation {
                    file: root.join("src/lib.rs"),
                    line: 25,
                    col: 0,
                },
                RefLocation {
                    file: root.join("src/lib.rs"),
                    line: 28,
                    col: 0,
                },
            ],
        );
        mock.add(root.join("src/lib.rs"), 20, vec![]);

        // `enrich_calls` reports `pairs.len()` before dedupe — that's the call
        // count, fine for telemetry. The on-graph state is what matters: only
        // one Calls edge survives `push_unique_edge`.
        let _ = enrich_calls(&mut graph, &mock, &root).await;
        let caller = graph.get_code_node("m::caller").unwrap();
        let calls: Vec<&Edge> = caller
            .edges
            .iter()
            .filter(|e| e.relation == Relation::Calls)
            .collect();
        assert_eq!(calls.len(), 1, "duplicate Calls edges must be deduped");
    }

    #[tokio::test]
    async fn enrich_calls_skips_fn_in_unknown_file() {
        let root = PathBuf::from("/repo");
        let mut graph = Graph::new();
        graph.insert_code_node(fn_node("m::callee", "callee", "src/lib.rs", 5));
        graph.insert_code_node(fn_node("m::caller", "caller", "src/lib.rs", 20));

        let mock = MockReferenceProvider::new();
        // Reference is in a file outside the workspace root.
        mock.add(
            root.join("src/lib.rs"),
            5,
            vec![RefLocation {
                file: PathBuf::from("/elsewhere/other.rs"),
                line: 100,
                col: 0,
            }],
        );
        mock.add(root.join("src/lib.rs"), 20, vec![]);

        let _ = enrich_calls(&mut graph, &mock, &root).await;
        let caller = graph.get_code_node("m::caller").unwrap();
        assert!(
            caller.edges.iter().all(|e| e.relation != Relation::Calls),
            "out-of-root reference must not produce a Calls edge"
        );
    }
}
