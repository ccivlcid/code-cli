//! tree-sitter Java symbol + import + class-relation extractor.
//!
//! Mapped onto existing `CodeKind`:
//! - `class` (incl. abstract / final) → `Struct`
//! - `record Foo(...)` → `Struct`
//! - `interface` and `@interface` → `Trait`
//! - `enum` → `Enum`
//! - methods (incl. constructors) → `Fn`
//! - top-level `static final TYPE NAME = …;` (UPPER_SNAKE) → `Const`
//!
//! Edges:
//! - `import a.b.C;` → `ImportsFrom` (target = `a.b.C`, with `static` stripped)
//! - `class Foo extends Bar` → `Extends`
//! - `class Foo implements Baz, Qux` → `ImplementsTrait` per supertype
//!
//! Uses the file's `package` declaration as the module prefix when present;
//! falls back to the relative path with separators replaced.

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

pub fn parse_java_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_java_content(&content, &rel)
}

pub fn parse_java_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    let tree = parse_tree(content);
    let module = tree
        .as_ref()
        .and_then(|t| detect_package(&t.root_node(), content))
        .unwrap_or_else(|| rel_to_module(rel_path));

    if let Some(tree) = tree {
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
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .ok()?;
    parser.parse(content, None)
}

fn detect_package(root: &Node, content: &str) -> Option<String> {
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        if child.kind() == "package_declaration" {
            let mut sub = child.walk();
            for piece in child.children(&mut sub) {
                if matches!(piece.kind(), "scoped_identifier" | "identifier") {
                    let raw = content.get(piece.byte_range())?;
                    return Some(raw.replace('.', "::"));
                }
            }
        }
    }
    None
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
        "class_declaration" => emit_class(node, content, module, rel_path, nodes, edges, seen),
        "record_declaration" => emit_named_def(
            node,
            CodeKind::Struct,
            content,
            module,
            rel_path,
            nodes,
            seen,
        ),
        "interface_declaration" | "annotation_type_declaration" => emit_named_def(
            node,
            CodeKind::Trait,
            content,
            module,
            rel_path,
            nodes,
            seen,
        ),
        "enum_declaration" => {
            emit_named_def(node, CodeKind::Enum, content, module, rel_path, nodes, seen)
        }
        "method_declaration" | "constructor_declaration" => {
            emit_named_def(node, CodeKind::Fn, content, module, rel_path, nodes, seen)
        }
        "field_declaration" => emit_field_const(node, content, module, rel_path, nodes, seen),
        "import_declaration" => emit_import(node, content, file_id, edges),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_class(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return;
    };
    let Some(name) = content.get(name_node.byte_range()) else {
        return;
    };
    push_node(
        name,
        CodeKind::Struct,
        node,
        content,
        module,
        rel_path,
        nodes,
        seen,
    );

    if let Some(superclass) = node.child_by_field_name("superclass") {
        let mut cursor = superclass.walk();
        for child in superclass.children(&mut cursor) {
            if let Some(parent_name) = identifier_of(&child, content) {
                push_edge(
                    edges,
                    Edge {
                        source: format!("{}::{}", module, name),
                        target: parent_name,
                        relation: Relation::Extends,
                    },
                );
                break;
            }
        }
    }

    if let Some(interfaces) = node.child_by_field_name("interfaces") {
        let mut cursor = interfaces.walk();
        for child in interfaces.children(&mut cursor) {
            if child.kind() != "type_list" {
                continue;
            }
            let mut tcursor = child.walk();
            for ty in child.children(&mut tcursor) {
                if ty.kind() == "," {
                    continue;
                }
                if let Some(iface) = identifier_of(&ty, content) {
                    push_edge(
                        edges,
                        Edge {
                            source: format!("{}::{}", module, name),
                            target: iface,
                            relation: Relation::ImplementsTrait,
                        },
                    );
                }
            }
        }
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

fn emit_field_const(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    if !has_modifiers(node, content, &["static", "final"]) {
        return;
    }
    let mut cursor = node.walk();
    for declarator in node.children_by_field_name("declarator", &mut cursor) {
        let Some(name_node) = declarator.child_by_field_name("name") else {
            continue;
        };
        let Some(name) = content.get(name_node.byte_range()) else {
            continue;
        };
        if !is_upper_snake(name) {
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

fn emit_import(node: &Node, content: &str, file_id: &NodeId, edges: &mut Vec<Edge>) {
    let Some(raw) = content.get(node.byte_range()) else {
        return;
    };
    let trimmed = raw.trim();
    let body = trimmed
        .strip_prefix("import")
        .unwrap_or(trimmed)
        .trim_end_matches(';')
        .trim();
    let body = body.strip_prefix("static").map(str::trim).unwrap_or(body);
    if !body.is_empty() {
        push_import(edges, file_id, body.to_string());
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
    let vis = if sig.contains("public ") {
        Visibility::Public
    } else if sig.contains("protected ") {
        Visibility::PubSuper
    } else if sig.contains("private ") {
        Visibility::Private
    } else {
        Visibility::PubCrate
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

fn push_edge(edges: &mut Vec<Edge>, edge: Edge) {
    if !edges.contains(&edge) {
        edges.push(edge);
    }
}

// ── helpers ──────────────────────────────────────────────────

fn identifier_of(node: &Node, content: &str) -> Option<String> {
    match node.kind() {
        "type_identifier" | "identifier" => content.get(node.byte_range()).map(str::to_string),
        "generic_type" => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if let Some(s) = identifier_of(&child, content) {
                    return Some(s);
                }
            }
            None
        }
        "scoped_type_identifier" | "scoped_identifier" => node
            .child_by_field_name("name")
            .and_then(|n| content.get(n.byte_range()))
            .map(str::to_string)
            .or_else(|| {
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    if let Some(s) = identifier_of(&child, content) {
                        return Some(s);
                    }
                }
                None
            }),
        _ => None,
    }
}

fn has_modifiers(node: &Node, content: &str, required: &[&str]) -> bool {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() != "modifiers" {
            continue;
        }
        let Some(text) = content.get(child.byte_range()) else {
            return false;
        };
        return required.iter().all(|kw| {
            text.split_whitespace()
                .any(|w| w == *kw || w.starts_with(&format!("{}\n", kw)))
        });
    }
    false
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
    let stem = rel.trim_end_matches(".java");
    stem.replace('/', "::").replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_class_with_extends_implements() {
        let src = r#"
package com.example.svc;

import java.util.List;
import com.example.api.Storage;

public class UserService extends BaseService implements Storage, AutoCloseable {
    public UserService() {}

    public void save(User u) {
        if (u == null) return;
    }

    private static int counter() {
        return 0;
    }

    public static final int MAX_RETRIES = 3;
}
"#;
        let (nodes, edges) = parse_java_content(src, "src/com/example/svc/UserService.java");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"UserService"), "got: {:?}", names);
        assert!(names.contains(&"save"));
        assert!(names.contains(&"counter"));
        assert!(names.contains(&"MAX_RETRIES"));

        let svc = nodes.iter().find(|n| n.name == "UserService").unwrap();
        assert_eq!(svc.kind, CodeKind::Struct);
        assert!(svc.parent_module.contains("com::example::svc"));

        let extends: Vec<&Edge> = edges
            .iter()
            .filter(|e| e.relation == Relation::Extends)
            .collect();
        assert_eq!(extends.len(), 1);
        assert_eq!(extends[0].target, "BaseService");

        let impls: Vec<&Edge> = edges
            .iter()
            .filter(|e| e.relation == Relation::ImplementsTrait)
            .collect();
        let impl_targets: Vec<&str> = impls.iter().map(|e| e.target.as_str()).collect();
        assert!(impl_targets.contains(&"Storage"));
        assert!(impl_targets.contains(&"AutoCloseable"));

        let imports: Vec<&str> = edges
            .iter()
            .filter(|e| e.relation == Relation::ImportsFrom)
            .map(|e| e.target.as_str())
            .collect();
        assert!(imports.contains(&"java.util.List"));
        assert!(imports.contains(&"com.example.api.Storage"));
    }

    #[test]
    fn extracts_interface_record_enum() {
        let src = r#"
package x;

public interface Greeter { String greet(String name); }
public record Point(int x, int y) {}
public enum Mode { READ, WRITE }
"#;
        let (nodes, _) = parse_java_content(src, "x/Things.java");
        let g = nodes.iter().find(|n| n.name == "Greeter").unwrap();
        assert_eq!(g.kind, CodeKind::Trait);
        let p = nodes.iter().find(|n| n.name == "Point").unwrap();
        assert_eq!(p.kind, CodeKind::Struct);
        let m = nodes.iter().find(|n| n.name == "Mode").unwrap();
        assert_eq!(m.kind, CodeKind::Enum);
    }

    #[test]
    fn imports_with_star_and_static() {
        let src = r#"
package z;
import java.util.*;
import static java.lang.Math.PI;
"#;
        let (_, edges) = parse_java_content(src, "z/X.java");
        let targets: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(targets.contains(&"java.util.*"));
        assert!(targets.contains(&"java.lang.Math.PI"));
    }

    #[test]
    fn skips_control_flow_keywords() {
        let src = r#"
class X {
    void run() {
        if (a) { }
        for (int i = 0; i < 10; i++) {}
        while (true) {}
        switch (a) {}
    }
}
"#;
        let (nodes, _) = parse_java_content(src, "X.java");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(!names.contains(&"if"));
        assert!(!names.contains(&"for"));
        assert!(!names.contains(&"while"));
        assert!(!names.contains(&"switch"));
        assert!(names.contains(&"run"));
    }
}
