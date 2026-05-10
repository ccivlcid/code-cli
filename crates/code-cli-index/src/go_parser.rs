//! tree-sitter Go symbol + import extractor.
//!
//! Walks the CST emitted by `tree-sitter-go`. Mapped onto existing `CodeKind`:
//! - `func Foo` (or `func (r Recv) Foo`) → `Fn`
//! - `type Foo struct` → `Struct`
//! - `type Foo interface` → `Trait`
//! - other `type Foo = …` / `type Foo Bar` → `TypeAlias`
//! - `const FOO = …` (incl. block form, capitalised initial) → `Const`
//!
//! Imports support both single `import "fmt"` and grouped
//! `import ( "fmt" "io" )` forms.

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

pub fn parse_go_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_go_content(&content, &rel)
}

pub fn parse_go_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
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
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).ok()?;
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
        "function_declaration" | "method_declaration" => {
            emit_named_def(node, CodeKind::Fn, content, module, rel_path, nodes, seen)
        }
        "type_spec" | "type_alias" => emit_type_spec(node, content, module, rel_path, nodes, seen),
        "const_spec" => emit_const_spec(node, content, module, rel_path, nodes, seen),
        "import_spec" => emit_import_spec(node, content, file_id, edges),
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

fn emit_type_spec(
    node: &Node,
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
    let kind = match node.child_by_field_name("type").map(|n| n.kind()) {
        Some("struct_type") => CodeKind::Struct,
        Some("interface_type") => CodeKind::Trait,
        _ => CodeKind::TypeAlias,
    };
    push_node(name, kind, node, content, module, rel_path, nodes, seen);
}

fn emit_const_spec(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    // const_spec: name (",") name … "=" value … — capture each capitalised name.
    let mut cursor = node.walk();
    for child in node.children_by_field_name("name", &mut cursor) {
        let Some(name) = content.get(child.byte_range()) else {
            continue;
        };
        if !name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase() || c == '_')
        {
            continue;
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
}

fn emit_import_spec(node: &Node, content: &str, file_id: &NodeId, edges: &mut Vec<Edge>) {
    let Some(path_node) = node.child_by_field_name("path") else {
        return;
    };
    if let Some(target) = unquote_string(content, &path_node) {
        push_import(edges, file_id, target);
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
    let vis = if name.chars().next().is_some_and(|c| c.is_uppercase()) {
        Visibility::Public
    } else {
        Visibility::Private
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

fn unquote_string(content: &str, node: &Node) -> Option<String> {
    let raw = content.get(node.byte_range())?.trim();
    let stripped = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('`').and_then(|s| s.strip_suffix('`')))?;
    Some(stripped.to_string())
}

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

fn rel_to_module(rel: &str) -> String {
    let stem = rel.trim_end_matches(".go");
    stem.replace('/', "::").replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_func_method_struct_interface() {
        let src = r#"
package server

func StartServer(addr string) error {
    return nil
}

func (s *Server) Handle(req *Request) {
}

type Server struct {
    addr string
}

type Handler interface {
    Handle(*Request) error
}

type StringList []string

const MAX_CONN = 100
"#;
        let (nodes, _) = parse_go_content(src, "pkg/server/server.go");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"StartServer"));
        assert!(names.contains(&"Handle"));
        assert!(names.contains(&"Server"));
        assert!(names.contains(&"Handler"));
        assert!(names.contains(&"StringList"));
        assert!(names.contains(&"MAX_CONN"));

        let server = nodes.iter().find(|n| n.name == "Server").unwrap();
        assert_eq!(server.kind, CodeKind::Struct);
        let handler = nodes.iter().find(|n| n.name == "Handler").unwrap();
        assert_eq!(handler.kind, CodeKind::Trait);
        let stringlist = nodes.iter().find(|n| n.name == "StringList").unwrap();
        assert_eq!(stringlist.kind, CodeKind::TypeAlias);
    }

    #[test]
    fn extracts_imports_single_and_block() {
        let src = r#"
package main

import "fmt"
import alias "io"

import (
    "context"
    "net/http"
    log "log/slog"
)
"#;
        let (_, edges) = parse_go_content(src, "main.go");
        let targets: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(targets.contains(&"fmt"));
        assert!(targets.contains(&"io"));
        assert!(targets.contains(&"context"));
        assert!(targets.contains(&"net/http"));
        assert!(targets.contains(&"log/slog"));
    }

    #[test]
    fn visibility_uses_capitalisation() {
        let src = "package x\nfunc Public() {}\nfunc private() {}\n";
        let (nodes, _) = parse_go_content(src, "x.go");
        let p = nodes.iter().find(|n| n.name == "Public").unwrap();
        let q = nodes.iter().find(|n| n.name == "private").unwrap();
        assert_eq!(p.visibility, Visibility::Public);
        assert_eq!(q.visibility, Visibility::Private);
    }
}
