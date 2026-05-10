//! Policy/wiki document parser.
//!
//! Frontmatter parser; previously a verbatim port from the now-deleted
//! `code-cli-core::wiki`. Canonical source.

use std::path::Path;

use serde::Deserialize;

use crate::types::{DocKind, Edge, NodeId, PolicyNode, Relation};

// ── Frontmatter schema ────────────────────────────────────────

/// YAML frontmatter shape for policy/wiki documents.
#[derive(Debug, Deserialize, Default)]
pub struct Frontmatter {
    /// Document type string (e.g. `"policy_doc"`, `"pattern_doc"`).
    #[serde(rename = "type")]
    pub doc_type: Option<String>,
    /// Keyword tags.
    pub tags: Option<Vec<String>>,
    /// Priority string (`"high"`, `"medium"`, `"low"`).
    pub priority: Option<String>,
    /// IDs of related nodes (generates `ImplementsSpecIn` edges).
    pub related: Option<Vec<String>>,
    /// One-line summary.
    pub summary: Option<String>,
}

// ── Public API ────────────────────────────────────────────────

/// Parse a single `.md` file into a [`PolicyNode`].
///
/// Returns `None` if the file cannot be read or has no valid YAML frontmatter.
pub fn parse_policy_file(path: &Path, root: &Path) -> Option<PolicyNode> {
    let content = std::fs::read_to_string(path).ok()?;
    parse_policy_content(&content, path, root)
}

/// Parse policy content from an in-memory string (testable without disk I/O).
pub fn parse_policy_content(content: &str, path: &Path, root: &Path) -> Option<PolicyNode> {
    let fm = parse_frontmatter(content)?;

    let rel_path = crate::path::to_canonical_rel_or_abs(path, root);

    let id: NodeId = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let kind = fm
        .doc_type
        .as_deref()
        .map(parse_doc_kind)
        .unwrap_or(DocKind::PolicyDoc);

    let tags = fm.tags.unwrap_or_default();
    let priority = fm.priority.unwrap_or_else(|| "medium".to_string());

    // Each `related:` entry becomes an `ImplementsSpecIn` edge
    // (policy → referenced code / other doc).
    let edges: Vec<Edge> = fm
        .related
        .unwrap_or_default()
        .into_iter()
        .map(|target| Edge {
            source: id.clone(),
            target,
            relation: Relation::ImplementsSpecIn,
        })
        .collect();

    Some(PolicyNode {
        id,
        kind,
        path: rel_path,
        tags,
        priority,
        summary: fm.summary,
        edges,
    })
}

// ── Frontmatter helpers ────────────────────────────────────────────────────

/// Extract and parse YAML frontmatter from markdown content.
///
/// Frontmatter must start with `---` on the first line and end
/// with another `---` line.
pub fn parse_frontmatter(content: &str) -> Option<Frontmatter> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }

    // Find the closing ---
    let after_first = &trimmed[3..].trim_start_matches(['\r', '\n']);
    let end_pos = after_first.find("\n---")?;
    let yaml_str = &after_first[..end_pos];

    serde_yaml::from_str(yaml_str).ok()
}

/// Read the body of a wiki file (everything after the frontmatter).
pub fn read_body(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    extract_body(&content)
}

/// Extract the body from in-memory content (testable without disk I/O).
pub fn extract_body(content: &str) -> Option<String> {
    let trimmed = content.trim_start();

    if !trimmed.starts_with("---") {
        return Some(content.to_string());
    }

    let after_first = &trimmed[3..].trim_start_matches(['\r', '\n']);
    if let Some(end_pos) = after_first.find("\n---") {
        let body_start = end_pos + 4; // skip "\n---"
        let body = after_first[body_start..].trim_start_matches(['\r', '\n']);
        Some(body.to_string())
    } else {
        Some(content.to_string())
    }
}

// ── DocKind mapping ───────────────────────────────────────────

fn parse_doc_kind(s: &str) -> DocKind {
    match s {
        "policy_doc" | "policy" => DocKind::PolicyDoc,
        "pattern_doc" | "pattern" => DocKind::PatternDoc,
        "code_reference" => DocKind::CodeReference,
        "template_code" | "template" => DocKind::TemplateCode,
        "example_impl" | "example" => DocKind::ExampleImpl,
        "guide" => DocKind::Guide,
        _ => DocKind::PolicyDoc,
    }
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn make_md(dir: &Path, name: &str, content: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn frontmatter_related_becomes_edge() {
        let dir = TempDir::new().unwrap();
        let content =
            "---\ntype: policy_doc\ntags: [auth]\npriority: high\nrelated: [ref-login]\n---\nbody";
        let path = make_md(dir.path(), "auth-policy.md", content);

        let node = parse_policy_file(&path, dir.path()).unwrap();
        assert_eq!(node.id, "auth-policy");
        assert_eq!(node.edges.len(), 1);
        assert_eq!(node.edges[0].target, "ref-login");
        assert_eq!(node.edges[0].relation, Relation::ImplementsSpecIn);
    }

    #[test]
    fn missing_frontmatter_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = make_md(dir.path(), "no-fm.md", "just body text");
        assert!(parse_policy_file(&path, dir.path()).is_none());
    }

    #[test]
    fn body_extraction_works() {
        let content = "---\ntype: policy_doc\n---\n# Heading\nBody text.";
        let body = extract_body(content).unwrap();
        assert!(body.contains("Heading"));
        assert!(!body.contains("---"));
    }

    #[test]
    fn multiple_related_entries_produce_multiple_edges() {
        let dir = TempDir::new().unwrap();
        let content =
            "---\ntype: policy_doc\ntags: []\nrelated: [fn_login, trait_AuthService]\n---\nbody";
        let path = make_md(dir.path(), "multi.md", content);

        let node = parse_policy_file(&path, dir.path()).unwrap();
        assert_eq!(node.edges.len(), 2);
        assert!(
            node.edges
                .iter()
                .all(|e| e.relation == Relation::ImplementsSpecIn)
        );
    }
}
