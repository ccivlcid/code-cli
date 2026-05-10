//! Prompt-injection formatting for [`super::Graph`].
//!
//! The shared budget arithmetic (`split_budget`, `priority_rank`,
//! `emit_*_nodes`) lives in `graph_format.rs`; this file owns the
//! Graph-method side that selects which nodes to format.

use super::{Graph, NodeRef};
use crate::graph::graph_format::{emit_code_nodes, emit_policy_nodes, priority_rank, split_budget};
use crate::types::{CodeNode, PolicyNode};

impl Graph {
    /// Format matched graph nodes for system prompt injection.
    ///
    /// Char-budgeted truncation (delegated to `graph_format::append_truncated`)
    /// is paired here with a code-floor budget split when both policy and code
    /// nodes match.
    ///
    /// # Budget rules (Decision D)
    /// - Total injected chars ≤ `total_budget_chars` (default caller passes 8000).
    /// - If both `policy_set` and `code_set` are non-empty: code receives ≥
    ///   `code_floor_chars` (default 2000); policy fills the remainder first,
    ///   and any unused code reserve rolls back to policy.
    /// - Policy-only match: code reserve unused → policy uses full budget.
    /// - Code-only match: policy reserve unused → code uses full budget.
    /// - No matches: returns `""`.
    ///
    /// `fan_out_one_hop` adds policy-neighbouring code nodes through a
    /// single BFS hop. Multi-hop traversal is intentionally not exposed —
    /// the v1 budget arithmetic relies on a bounded match set, and every
    /// existing caller passed depth 0 or 1.
    pub fn format_for_prompt(
        &self,
        keywords: &[&str],
        total_budget_chars: usize,
        code_floor_chars: usize,
        fan_out_one_hop: bool,
    ) -> String {
        if keywords.is_empty() || total_budget_chars == 0 {
            return String::new();
        }

        let (mut policy_nodes, mut code_nodes) =
            self.collect_matched_nodes(keywords, fan_out_one_hop);

        if policy_nodes.is_empty() && code_nodes.is_empty() {
            return String::new();
        }

        // Sort policy by priority desc, code by name asc (stable order).
        policy_nodes.sort_by(|a, b| priority_rank(&b.priority).cmp(&priority_rank(&a.priority)));
        code_nodes.sort_by(|a, b| a.name.cmp(&b.name));

        let mut output = String::from("\n[Graph Context]\n");

        let (policy_budget, code_budget) = split_budget(
            total_budget_chars,
            code_floor_chars,
            policy_nodes.is_empty(),
            code_nodes.is_empty(),
        );

        emit_policy_nodes(&policy_nodes, policy_budget, &mut output);
        emit_code_nodes(&code_nodes, code_budget, &mut output);

        output
    }

    /// Collect policy and code nodes matching `keywords`, with optional BFS fan-out.
    fn collect_matched_nodes<'a>(
        &'a self,
        keywords: &[&str],
        fan_out_one_hop: bool,
    ) -> (Vec<&'a PolicyNode>, Vec<&'a CodeNode>) {
        let mut seen_policy: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut seen_code: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut policy_out: Vec<&PolicyNode> = Vec::new();
        let mut code_out: Vec<&CodeNode> = Vec::new();

        for kw in keywords {
            let lower = kw.to_lowercase();
            self.collect_by_tag(&lower, &mut seen_policy, &mut policy_out);
            self.collect_by_name(kw, &lower, &mut seen_code, &mut code_out);
        }
        if fan_out_one_hop {
            self.fan_out_bfs(&policy_out, &mut seen_code, &mut code_out);
        }
        (policy_out, code_out)
    }

    fn collect_by_tag<'a>(
        &'a self,
        lower: &str,
        seen: &mut std::collections::HashSet<&'a str>,
        out: &mut Vec<&'a PolicyNode>,
    ) {
        if let Some(ids) = self.tag_index.get(lower) {
            for id in ids {
                if seen.insert(id.as_str()) {
                    if let Some(n) = self.policy_nodes.get(id) {
                        out.push(n);
                    }
                }
            }
        }
    }

    fn collect_by_name<'a>(
        &'a self,
        _kw: &str,
        lower: &str,
        seen: &mut std::collections::HashSet<&'a str>,
        out: &mut Vec<&'a CodeNode>,
    ) {
        // Single lowercased lookup — index is lowercase-only since the
        // double-registration cleanup.
        if let Some(ids) = self.name_index.get(lower) {
            for id in ids {
                if seen.insert(id.as_str()) {
                    if let Some(n) = self.code_nodes.get(id) {
                        out.push(n);
                    }
                }
            }
        }
    }

    fn fan_out_bfs<'a>(
        &'a self,
        policy_nodes: &[&'a PolicyNode],
        seen_code: &mut std::collections::HashSet<&'a str>,
        code_out: &mut Vec<&'a CodeNode>,
    ) {
        let policy_ids: Vec<String> = policy_nodes.iter().map(|n| n.id.clone()).collect();
        for id in &policy_ids {
            for (_edge, node_ref) in self.bfs_one_hop(id, None) {
                if let NodeRef::Code(cn) = node_ref {
                    if seen_code.insert(cn.id.as_str()) {
                        code_out.push(cn);
                    }
                }
            }
        }
    }
}
