//! Edge attachment and BFS traversal for [`super::Graph`].

use super::{Direction, Graph, NodeRef};
use crate::types::{Edge, Relation};

impl Graph {
    /// Collect all outbound edges for a node ID.
    pub fn edges_for(&self, id: &str) -> Vec<&Edge> {
        if let Some(node) = self.code_nodes.get(id) {
            return node.edges.iter().collect();
        }
        if let Some(node) = self.policy_nodes.get(id) {
            return node.edges.iter().collect();
        }
        Vec::new()
    }

    /// BFS one hop in the **outbound** direction. Thin wrapper around
    /// [`Graph::bfs_one_hop_directed`] for backwards compatibility with v1
    /// callers.
    pub fn bfs_one_hop<'a>(
        &'a self,
        node_id: &str,
        relation_filter: Option<&[Relation]>,
    ) -> Vec<(Edge, NodeRef<'a>)> {
        self.bfs_one_hop_directed(node_id, Direction::Outbound, relation_filter)
    }

    /// BFS one hop in the requested direction.
    ///
    /// - `Direction::Outbound` — edges where `node_id` is the source. Walks
    ///   each node's `edges` list. v1 default behaviour.
    /// - `Direction::Inbound` — edges where `node_id` is the target. Walks
    ///   the reverse index populated by [`Graph::attach_code_edge`]. The
    ///   `NodeRef` returned for each result is the *source* of the inbound
    ///   edge (the caller / importer / implementor side), not the queried
    ///   node. File-level edges whose source is a file path rather than a
    ///   node id are skipped because their source does not resolve to a
    ///   single node.
    /// - `Direction::Both` — union of the two, deduplicated by neighbour
    ///   `NodeId`.
    ///
    /// Returns `(edge, neighbour)` tuples. The neighbour is whichever side
    /// of the edge is *not* the queried node.
    pub fn bfs_one_hop_directed<'a>(
        &'a self,
        node_id: &str,
        direction: Direction,
        relation_filter: Option<&[Relation]>,
    ) -> Vec<(Edge, NodeRef<'a>)> {
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut results = Vec::new();

        if matches!(direction, Direction::Outbound | Direction::Both) {
            for edge in self.edges_for(node_id) {
                if let Some(filter) = relation_filter {
                    if !filter.contains(&edge.relation) {
                        continue;
                    }
                }
                for node_ref in self.resolve_target_refs(&edge.target) {
                    let neighbour_id = node_ref.id();
                    if !seen.insert(neighbour_id.to_string()) {
                        continue;
                    }
                    results.push((edge.clone(), node_ref));
                }
            }
        }

        if matches!(direction, Direction::Inbound | Direction::Both) {
            if let Some(incoming) = self.incoming_edges.get(node_id) {
                for edge in incoming {
                    if let Some(filter) = relation_filter {
                        if !filter.contains(&edge.relation) {
                            continue;
                        }
                    }
                    for node_ref in self.resolve_target_refs(&edge.source) {
                        let neighbour_id = node_ref.id();
                        if !seen.insert(neighbour_id.to_string()) {
                            continue;
                        }
                        results.push((edge.clone(), node_ref));
                    }
                }
            }
        }

        results
    }

    pub(super) fn attach_code_edge(&mut self, edge: Edge) {
        if let Some(node) = self.code_nodes.get_mut(&edge.source) {
            push_unique_edge(&mut node.edges, edge.clone());
            self.record_incoming(edge);
            return;
        }
        let mut attached = false;
        for node in self
            .code_nodes
            .values_mut()
            .filter(|node| node.path == edge.source)
        {
            push_unique_edge(&mut node.edges, edge.clone());
            attached = true;
        }
        if attached {
            // File-level edges (e.g. `imports_from` whose source is the file
            // path) get fanned out to every symbol in the file on the outbound
            // side, but the reverse index still keys by `edge.target` once.
            // Inbound traversal will simply skip these because the file-path
            // source does not resolve to a node.
            self.record_incoming(edge);
        } else {
            tracing::debug!(
                "Dropping graph edge with unresolved source '{}'",
                edge.source
            );
        }
    }

    fn record_incoming(&mut self, edge: Edge) {
        let target = edge.target.clone();
        let bucket = self.incoming_edges.entry(target).or_default();
        push_unique_edge(bucket, edge);
    }

    pub(super) fn resolve_target_refs<'a>(&'a self, target: &str) -> Vec<NodeRef<'a>> {
        if let Some(node) = self.code_nodes.get(target) {
            return vec![NodeRef::Code(node)];
        }
        if let Some(node) = self.policy_nodes.get(target) {
            return vec![NodeRef::Policy(node)];
        }
        let short = target.rsplit("::").next().unwrap_or(target);
        // name_index is lowercased on insertion. Lookups need the same
        // normalisation; both the fully-qualified target and its short form
        // are tried so call sites that route imports / Calls edges through
        // either shape resolve consistently.
        let lower_target = target.to_lowercase();
        let lower_short = short.to_lowercase();
        let Some(ids) = self
            .name_index
            .get(&lower_target)
            .or_else(|| self.name_index.get(&lower_short))
        else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|id| self.code_nodes.get(id).map(NodeRef::Code))
            .collect()
    }
}

pub(super) fn push_unique_edge(edges: &mut Vec<Edge>, edge: Edge) {
    if !edges.contains(&edge) {
        edges.push(edge);
    }
}
