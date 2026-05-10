//! tree-sitter Python symbol + import extractor.
//!
//! Walks the CST emitted by `tree-sitter-python`. Mapped onto existing
//! `CodeKind`:
//! - `def` / `async def` → `Fn`
//! - `class Foo:` → `Struct`
//! - top-level `FOO = ...` (UPPER_SNAKE, column 0) → `Const`
//!
//! Imports support `import x[, y]`, `from x import ...`, relative
//! `from .pkg import a` (target = leading dots + module path).

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

pub fn parse_python_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_python_content(&content, &rel)
}

pub fn parse_python_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let module = rel_to_module(rel_path);
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    if let Some(tree) = parse_tree(content) {
        let file_id: NodeId = rel_path.to_string();
        walk(
            &tree.root_node(),
            content,
            &module,
            rel_path,
            &file_id,
            &mut nodes,
            &mut edges,
            &mut seen,
        );
    }

    (nodes, edges)
}

fn parse_tree(content: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_python::LANGUAGE.into())
        .ok()?;
    parser.parse(content, None)
}

#[allow(clippy::too_many_arguments)]
fn walk(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    file_id: &NodeId,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    handle(node, content, module, rel_path, file_id, nodes, edges, seen);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk(
            &child, content, module, rel_path, file_id, nodes, edges, seen,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn handle(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    file_id: &NodeId,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    match node.kind() {
        "function_definition" => {
            emit_named_def(node, CodeKind::Fn, content, module, rel_path, nodes, seen)
        }
        "class_definition" => emit_named_def(
            node,
            CodeKind::Struct,
            content,
            module,
            rel_path,
            nodes,
            seen,
        ),
        "assignment" => maybe_emit_const(node, content, module, rel_path, nodes, seen),
        "import_statement" => emit_import_targets(node, content, file_id, edges),
        "import_from_statement" => emit_from_import(node, content, file_id, edges),
        _ => {}
    }
}

fn emit_named_def(
    node: &Node,
    kind: CodeKind,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    let Some(name) = content.get(name_node.byte_range()) else {
        return;
    };
    push_node(name, kind, node, content, module, rel_path, nodes, seen);
}

fn maybe_emit_const(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    // Restrict to module-scope assignments (column 0). Mirrors the regex's
    // `^([A-Z]…)` anchor — anything indented is class-scope or local.
    if node.start_position().column != 0 {
        return;
    }
    let Some(left) = node.child_by_field_name("left") else {
        return;
    };
    if left.kind() != "identifier" {
        return;
    }
    let Some(name) = content.get(left.byte_range()) else {
        return;
    };
    if !is_upper_snake(name) {
        return;
    }
    push_node(
        name,
        CodeKind::Const,
        node,
        content,
        module,
        rel_path,
        nodes,
        seen,
    );
}

fn emit_import_targets(node: &Node, content: &str, file_id: &NodeId, edges: &mut Vec<Edge>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let target_text = match child.kind() {
            "dotted_name" => content.get(child.byte_range()).map(str::to_string),
            "aliased_import" => child
                .child_by_field_name("name")
                .and_then(|n| content.get(n.byte_range()))
                .map(str::to_string),
            _ => None,
        };
        if let Some(target) = target_text {
            push_import(edges, file_id, target);
        }
    }
}

fn emit_from_import(node: &Node, content: &str, file_id: &NodeId, edges: &mut Vec<Edge>) {
    let Some(module_node) = node.child_by_field_name("module_name") else {
        // `from . import a` may not have a module_name field — fall back to
        // walking children for a `relative_import` node.
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "relative_import"
                && let Some(text) = content.get(child.byte_range())
            {
                push_import(edges, file_id, text.trim().to_string());
                return;
            }
        }
        return;
    };
    if let Some(text) = content.get(module_node.byte_range()) {
        push_import(edges, file_id, text.trim().to_string());
    }
}

#[allow(clippy::too_many_arguments)]
fn push_node(
    name: &str,
    kind: CodeKind,
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    if !seen.insert((name.to_string(), format!("{:?}", kind))) {
        return;
    }
    let line_no = node.start_position().row + 1;
    let line_start = line_start_for_byte(content, node.start_byte());
    let sig = first_line_at(content, line_start);
    let vis = if name.starts_with('_') {
        Visibility::Private
    } else {
        Visibility::Public
    };
    nodes.push(CodeNode {
        id: format!("{}::{}", module, name),
        name: name.to_string(),
        parent_module: module.to_string(),
        kind,
        path: rel_path.to_string(),
        line: line_no,
        signature: sig,
        visibility: vis,
        tags: Vec::new(),
        edges: Vec::new(),
    });
}

fn push_import(edges: &mut Vec<Edge>, file_id: &NodeId, target: String) {
    let edge = Edge {
        source: file_id.clone(),
        target,
        relation: Relation::ImportsFrom,
    };
    if !edges.contains(&edge) {
        edges.push(edge);
    }
}

// ── helpers ──────────────────────────────────────────────────

fn line_start_for_byte(content: &str, byte_pos: usize) -> usize {
    content
        .get(..byte_pos)
        .and_then(|s| s.rfind('\n').map(|p| p + 1))
        .unwrap_or(0)
}

fn first_line_at(content: &str, byte_pos: usize) -> String {
    content
        .get(byte_pos..)
        .and_then(|s| s.lines().next())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn is_upper_snake(name: &str) -> bool {
    let Some(first) = name.chars().next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        return false;
    }
    name.len() >= 2
}

fn rel_to_module(rel: &str) -> String {
    let stem = rel.trim_end_matches(".pyi").trim_end_matches(".py");
    stem.replace('/', "::").replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_def_and_class() {
        let src = r#"
def greet(name):
    return f"hi {name}"

async def fetch(url):
    pass

class Greeter:
    def __init__(self):
        pass

ANSWER = 42
_PRIVATE = 1
"#;
        let (nodes, _) = parse_python_content(src, "src/lib.py");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"greet"));
        assert!(names.contains(&"fetch"));
        assert!(names.contains(&"Greeter"));
        assert!(names.contains(&"ANSWER"));
        // Underscore-prefixed names don't match the UPPER_SNAKE filter — skipped.
        assert!(!names.contains(&"_PRIVATE"));
    }

    #[test]
    fn extracts_imports() {
        let src = r#"
import os
import sys, json
from typing import List, Dict
from . import sibling
from ..pkg import thing
"#;
        let (_, edges) = parse_python_content(src, "x.py");
        let targets: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(targets.contains(&"os"));
        assert!(targets.contains(&"sys"));
        assert!(targets.contains(&"json"));
        assert!(targets.contains(&"typing"));
    }

    #[test]
    fn detects_visibility_underscore() {
        let src = "def _internal():\n    pass\n\ndef public():\n    pass\n";
        let (nodes, _) = parse_python_content(src, "x.py");
        let internal = nodes.iter().find(|n| n.name == "_internal").unwrap();
        let public = nodes.iter().find(|n| n.name == "public").unwrap();
        assert_eq!(internal.visibility, Visibility::Private);
        assert_eq!(public.visibility, Visibility::Public);
    }
}
