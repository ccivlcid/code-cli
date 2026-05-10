//! In-memory graph: nodes by ID, dual tag+name indexes.
//!
//! Lookup, traversal, and prompt formatting live in sibling modules so this
//! file stays under the project's 500-line file budget while keeping the
//! `Graph` struct as the single source of truth for node storage and
//! insertion invariants.

#[path = "graph_format.rs"]
pub(crate) mod graph_format;

#[path = "graph_find.rs"]
mod graph_find;

#[path = "graph_traversal.rs"]
mod graph_traversal;

#[path = "graph_prompt.rs"]
mod graph_prompt;

use std::collections::HashMap;

use crate::types::{CodeNode, Edge, NodeId, PolicyNode};

// Re-export so `graph_tests.rs` can keep `use super::*;` and reach `NodeKind`
// without re-listing the type at every test call site.
#[cfg(test)]
pub(crate) use crate::types::NodeKind;

// ── Graph ─────────────────────────────────────────────────────

/// Unified in-memory graph of code symbols and policy/wiki nodes.
///
/// Two indexes accelerate lookup:
/// - `tag_index`: lowercase tag → `Vec<NodeId>` (from policy node frontmatter).
/// - `name_index`: identifier name → `Vec<NodeId>` (from `CodeNode.name`; multimap
///   because multiple modules may define an identical name like `new`).
///
/// `Clone` is implemented so post-build mutators (e.g. `lsp_calls::enrich_calls`)
/// can take a private copy of the immutable shared graph, modify it, and the
/// caller can atomically install the new copy into a `GraphHandle`.
#[derive(Debug, Default, Clone)]
pub struct Graph {
    pub(crate) code_nodes: HashMap<NodeId, CodeNode>,
    pub(crate) policy_nodes: HashMap<NodeId, PolicyNode>,
    /// tag_index: lowercased tag → node IDs (policy nodes primarily).
    pub(crate) tag_index: HashMap<String, Vec<NodeId>>,
    /// name_index: identifier name (original case) → node IDs (code nodes).
    pub(crate) name_index: HashMap<String, Vec<NodeId>>,
    /// Reverse edge index: `edge.target` → list of incoming edges (each edge's
    /// `source` is the caller / importer / implementor side). Populated by
    /// `attach_code_edge` so [`Graph::bfs_one_hop_directed`] can answer
    /// "who calls / imports / implements X?" without scanning every node.
    ///
    /// File-level edges (where `edge.source` is a file path rather than a node
    /// id) still appear here keyed by their target, but their source does not
    /// resolve to a node — `bfs_one_hop_directed` skips those when traversing
    /// inbound, matching the parser's intent.
    pub(crate) incoming_edges: HashMap<NodeId, Vec<Edge>>,
}

/// Direction filter for [`Graph::bfs_one_hop_directed`].
///
/// `Outbound` is the v1 default and matches the original [`Graph::bfs_one_hop`]
/// behaviour. `Inbound` answers reverse-direction questions ("who calls X?")
/// using the reverse edge index. `Both` returns the union and deduplicates by
/// neighbour `NodeId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Edges where `node_id` is the **source** (the queried node points at
    /// neighbours).
    #[default]
    Outbound,
    /// Edges where `node_id` is the **target** (neighbours point at the
    /// queried node).
    Inbound,
    /// Both directions, deduplicated by neighbour `NodeId`.
    Both,
}

impl Graph {
    /// Create an empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    // ── Insertion ─────────────────────────────────────────────

    /// Insert a code node and update indexes.
    pub fn insert_code_node(&mut self, node: CodeNode) {
        // Lowercase-only index. Lookups normalise the query the same way so
        // case-sensitive and case-insensitive callers see identical results
        // without paying for a parallel original-case index. Original case is
        // still preserved on `CodeNode.name`, which is what callers display.
        let lower = node.name.to_lowercase();
        self.name_index
            .entry(lower)
            .or_default()
            .push(node.id.clone());
        self.code_nodes.insert(node.id.clone(), node);
    }

    /// Attach parsed code edges after all nodes for a build have been inserted.
    ///
    /// Parsers emit either symbol-level edges (`source == node.id`) or
    /// file-level edges (`source == node.path`) such as imports. Graph
    /// traversal reads edges from nodes, so file-level edges are attached to
    /// every symbol in that file. That is conservative but correct enough for
    /// module-scoped import context.
    pub fn insert_code_edges<I>(&mut self, edges: I)
    where
        I: IntoIterator<Item = Edge>,
    {
        for edge in edges {
            self.attach_code_edge(edge);
        }
    }

    /// Insert a policy node and update indexes.
    pub fn insert_policy_node(&mut self, node: PolicyNode) {
        // tag_index: keyed by each lowercased tag.
        for tag in &node.tags {
            self.tag_index
                .entry(tag.to_lowercase())
                .or_default()
                .push(node.id.clone());
        }
        self.policy_nodes.insert(node.id.clone(), node);
    }

    // ── Read access ───────────────────────────────────────────

    /// Total node count (code + policy).
    pub fn len(&self) -> usize {
        self.code_nodes.len() + self.policy_nodes.len()
    }

    /// Whether the graph is empty.
    pub fn is_empty(&self) -> bool {
        self.code_nodes.is_empty() && self.policy_nodes.is_empty()
    }

    /// Iterate all code nodes.
    pub fn all_code_nodes(&self) -> impl Iterator<Item = &CodeNode> {
        self.code_nodes.values()
    }

    /// Iterate all policy nodes.
    pub fn all_policy_nodes(&self) -> impl Iterator<Item = &PolicyNode> {
        self.policy_nodes.values()
    }

    /// Look up a code node by ID.
    pub fn get_code_node(&self, id: &str) -> Option<&CodeNode> {
        self.code_nodes.get(id)
    }

    /// Look up a policy node by ID.
    pub fn get_policy_node(&self, id: &str) -> Option<&PolicyNode> {
        self.policy_nodes.get(id)
    }
}

// ── FindResult ────────────────────────────────────────────────

/// A node returned by [`Graph::find`].
#[derive(Debug)]
pub enum FindResult<'a> {
    Code(&'a CodeNode),
    Policy(&'a PolicyNode),
}

// ── NodeRef ───────────────────────────────────────────────────

/// A borrowed reference to any graph node, returned by [`Graph::bfs_one_hop`].
#[derive(Debug)]
pub enum NodeRef<'a> {
    Code(&'a CodeNode),
    Policy(&'a PolicyNode),
}

impl<'a> NodeRef<'a> {
    /// The wrapped node's id — `CodeNode.id` or `PolicyNode.id` depending on
    /// the variant.
    pub fn id(&self) -> &'a str {
        match self {
            Self::Code(node) => &node.id,
            Self::Policy(node) => &node.id,
        }
    }
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
