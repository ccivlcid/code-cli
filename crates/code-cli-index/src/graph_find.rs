//! Lookup paths for [`super::Graph`]: tag-, name-, and prefix-based search
//! plus the keyword extractor used during prompt enrichment.

use regex::Regex;

use super::{FindResult, Graph};
use crate::graph::graph_format::is_stop_word;
use crate::types::NodeKind;

impl Graph {
    /// Find nodes matching `query` by tag or name prefix.
    ///
    /// `kinds` filters to specific `NodeKind` discriminants when non-empty.
    /// Returns at most `limit` results (default 20 if 0 is passed).
    pub fn find(&self, query: &str, kinds: &[NodeKind], limit: usize) -> Vec<FindResult<'_>> {
        let max = if limit == 0 { 20 } else { limit };
        let lower_q = query.to_lowercase();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut results: Vec<FindResult> = Vec::new();

        self.find_by_tag(&lower_q, kinds, &mut seen, &mut results);
        self.find_by_name(query, &lower_q, kinds, &mut seen, &mut results);
        self.find_by_prefix(&lower_q, kinds, max, &mut seen, &mut results);

        results.truncate(max);
        results
    }

    fn find_by_tag<'a>(
        &'a self,
        lower_q: &str,
        kinds: &[NodeKind],
        seen: &mut std::collections::HashSet<String>,
        results: &mut Vec<FindResult<'a>>,
    ) {
        if let Some(ids) = self.tag_index.get(lower_q) {
            for id in ids {
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(node) = self.policy_nodes.get(id) {
                    let nk = NodeKind::Doc(node.kind.clone());
                    if kind_matches(&nk, kinds) {
                        results.push(FindResult::Policy(node));
                    }
                }
            }
        }
    }

    fn find_by_name<'a>(
        &'a self,
        _query: &str,
        lower_q: &str,
        kinds: &[NodeKind],
        seen: &mut std::collections::HashSet<String>,
        results: &mut Vec<FindResult<'a>>,
    ) {
        // Index is lowercased on insertion, so a single lowercased lookup
        // covers both case-sensitive and case-insensitive callers.
        if let Some(ids) = self.name_index.get(lower_q) {
            for id in ids {
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(node) = self.code_nodes.get(id) {
                    let nk = NodeKind::Code(node.kind.clone());
                    if kind_matches(&nk, kinds) {
                        results.push(FindResult::Code(node));
                    }
                }
            }
        }
    }

    fn find_by_prefix<'a>(
        &'a self,
        lower_q: &str,
        kinds: &[NodeKind],
        max: usize,
        seen: &mut std::collections::HashSet<String>,
        results: &mut Vec<FindResult<'a>>,
    ) {
        for (id, node) in &self.code_nodes {
            if results.len() >= max {
                break;
            }
            let matches = !seen.contains(id)
                && (id.to_lowercase().contains(lower_q)
                    || node.name.to_lowercase().contains(lower_q));
            if matches {
                let nk = NodeKind::Code(node.kind.clone());
                if kind_matches(&nk, kinds) {
                    seen.insert(id.clone());
                    results.push(FindResult::Code(node));
                }
            }
        }
        for (id, node) in &self.policy_nodes {
            if results.len() >= max {
                break;
            }
            if !seen.contains(id) && id.to_lowercase().contains(lower_q) {
                let nk = NodeKind::Doc(node.kind.clone());
                if kind_matches(&nk, kinds) {
                    seen.insert(id.clone());
                    results.push(FindResult::Policy(node));
                }
            }
        }
    }

    /// Extract graph-relevant keywords from a user message.
    ///
    /// Identifier-boundary tokenization:
    /// 1. Tokenise at `\b[a-zA-Z_][a-zA-Z0-9_]*\b`.
    /// 2. Filter stop-words and tokens shorter than 3 chars.
    /// 3. Match against `tag_index` (lowercased) AND `name_index` (original case).
    /// 4. Deduplicate by `NodeId`.
    pub fn extract_keywords<'a>(&'a self, message: &str) -> Vec<&'a str> {
        static IDENT_RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = IDENT_RE.get_or_init(|| {
            Regex::new(r"\b[a-zA-Z_][a-zA-Z0-9_]*\b")
                .unwrap_or_else(|_| unreachable!("invalid hardcoded regex"))
        });

        let mut matched: Vec<&str> = Vec::new();
        let mut seen_ids: std::collections::HashSet<&str> = std::collections::HashSet::new();

        for m in re.find_iter(message) {
            let token = m.as_str();
            if token.len() < 3 || is_stop_word(token) {
                continue;
            }
            let lower = token.to_lowercase();
            self.match_token_by_tag(&lower, &mut seen_ids, &mut matched);
            self.match_token_by_name(token, &lower, &mut seen_ids, &mut matched);
        }

        matched
    }

    fn match_token_by_tag<'a>(
        &'a self,
        lower: &str,
        seen_ids: &mut std::collections::HashSet<&'a str>,
        matched: &mut Vec<&'a str>,
    ) {
        if let Some(ids) = self.tag_index.get(lower) {
            for id in ids {
                if seen_ids.insert(id.as_str()) {
                    if let Some(node) = self.policy_nodes.get(id) {
                        for tag in &node.tags {
                            if tag.to_lowercase() == lower {
                                matched.push(tag.as_str());
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    fn match_token_by_name<'a>(
        &'a self,
        _token: &str,
        lower: &str,
        seen_ids: &mut std::collections::HashSet<&'a str>,
        matched: &mut Vec<&'a str>,
    ) {
        // Single lowercased lookup since the index stores only lowercase
        // keys. Original-case identifiers survive on `node.name`.
        if let Some(ids) = self.name_index.get(lower) {
            for id in ids {
                if seen_ids.insert(id.as_str()) {
                    if let Some(node) = self.code_nodes.get(id) {
                        matched.push(node.name.as_str());
                    }
                }
            }
        }
    }
}

fn kind_matches(node_kind: &NodeKind, filter: &[NodeKind]) -> bool {
    if filter.is_empty() {
        return true;
    }
    filter.iter().any(|k| k == node_kind)
}
