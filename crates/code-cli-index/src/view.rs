//! Gen1-compatible read-only view file writer.
//!
//! Writes `.code-cli/index/graph.json` in the flat gen1 shape:
//! `{ version, description, nodes: [{ dir, file, tags }], tables: [] }`.
//!
//! This file is regenerated atomically on every full reindex and is never
//! updated incrementally. It is read by no production code — it exists for
//! human and AI inspection only.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use tokio::io::AsyncWriteExt;

use crate::graph::Graph;
use crate::types::IndexError;

// ── View-file shape ───────────────────────────────────────────

/// Top-level structure of the gen1-compatible view file.
#[derive(Debug, Serialize)]
pub struct ViewFile {
    pub version: u32,
    pub description: &'static str,
    pub nodes: Vec<ViewNode>,
    pub tables: Vec<serde_json::Value>,
}

/// One entry per source file in the view file.
#[derive(Debug, Serialize)]
pub struct ViewNode {
    pub dir: String,
    pub file: String,
    pub tags: Vec<String>,
}

// ── Public API ────────────────────────────────────────────────

/// Regenerate `.code-cli/index/graph.json` from the current graph state.
///
/// Uses an atomic tmp-then-rename write. Called only from full-reindex
/// paths (`GraphHandle::ensure`, `force_rebuild`, `bump_generation_and_set_root`).
pub async fn write_view_file(graph: &Graph, root: &Path) -> Result<(), IndexError> {
    let view = build_view(graph);
    let bytes = serde_json::to_vec_pretty(&view)?;

    let dir = root.join(".code-cli").join("index");
    tokio::fs::create_dir_all(&dir).await?;

    let dest = dir.join("graph.json");
    let tmp = dir.join("graph.json.tmp");

    let mut file = tokio::fs::File::create(&tmp).await?;
    file.write_all(&bytes).await?;
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&tmp, &dest).await?;

    Ok(())
}

// ── Builder ───────────────────────────────────────────────────

fn build_view(graph: &Graph) -> ViewFile {
    // Aggregate tags per source file path.
    let mut file_tags: HashMap<String, Vec<String>> = HashMap::new();

    for node in graph.all_code_nodes() {
        let entry = file_tags.entry(node.path.clone()).or_default();
        for tag in &node.tags {
            if !entry.contains(tag) {
                entry.push(tag.clone());
            }
        }
    }

    for node in graph.all_policy_nodes() {
        let entry = file_tags.entry(node.path.clone()).or_default();
        for tag in &node.tags {
            if !entry.contains(tag) {
                entry.push(tag.clone());
            }
        }
    }

    let mut nodes: Vec<ViewNode> = file_tags
        .into_iter()
        .map(|(path, mut tags)| {
            tags.sort();
            let (dir, file) = split_dir_file(&path);
            ViewNode { dir, file, tags }
        })
        .collect();

    // Sort for deterministic output.
    nodes.sort_by(|a, b| a.dir.cmp(&b.dir).then_with(|| a.file.cmp(&b.file)));

    ViewFile {
        version: 1,
        description: "auto-generated read-only view; do not edit",
        nodes,
        tables: Vec::new(),
    }
}

fn split_dir_file(path: &str) -> (String, String) {
    match path.rfind('/') {
        Some(pos) => (path[..pos].to_string(), path[pos + 1..].to_string()),
        None => (String::new(), path.to_string()),
    }
}

// ── Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Graph;
    use crate::types::{CodeKind, CodeNode, DocKind, PolicyNode, Visibility};
    use tempfile::TempDir;

    fn make_code_node(name: &str, path: &str) -> CodeNode {
        CodeNode {
            id: format!("mod::{}", name),
            name: name.to_string(),
            parent_module: "mod".to_string(),
            kind: CodeKind::Fn,
            path: path.to_string(),
            line: 1,
            signature: format!("fn {}()", name),
            visibility: Visibility::Public,
            tags: vec![],
            edges: vec![],
        }
    }

    fn make_policy_node(id: &str, path: &str, tags: Vec<&str>) -> PolicyNode {
        PolicyNode {
            id: id.to_string(),
            kind: DocKind::PolicyDoc,
            path: path.to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            priority: "medium".to_string(),
            summary: None,
            edges: vec![],
        }
    }

    #[tokio::test]
    async fn view_file_emitted_on_reindex() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();

        let mut graph = Graph::new();
        graph.insert_code_node(make_code_node(
            "run_turn_loop",
            "crates/code-cli-core/src/engine.rs",
        ));
        graph.insert_policy_node(make_policy_node(
            "auth-policy",
            ".code-cli/wiki/auth-policy.md",
            vec!["auth", "session"],
        ));

        write_view_file(&graph, root).await.unwrap();

        let view_path = root.join(".code-cli").join("index").join("graph.json");
        assert!(view_path.exists());

        let bytes = std::fs::read(&view_path).unwrap();
        let val: serde_json::Value = serde_json::from_slice(&bytes).unwrap();

        // Shape checks matching gen1 spec
        assert_eq!(val["version"], 1);
        assert!(
            val["description"]
                .as_str()
                .unwrap()
                .contains("auto-generated")
        );
        assert!(val["nodes"].is_array());
        assert!(val["tables"].is_array());

        let nodes = val["nodes"].as_array().unwrap();
        assert!(!nodes.is_empty());

        // Each node has dir, file, tags
        for node in nodes {
            assert!(node.get("dir").is_some());
            assert!(node.get("file").is_some());
            assert!(node["tags"].is_array());
        }
    }
}
