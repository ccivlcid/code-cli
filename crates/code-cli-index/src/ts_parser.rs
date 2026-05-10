//! tree-sitter TypeScript / JavaScript symbol + import extractor.
//!
//! Walks the CST emitted by `tree-sitter-typescript`. The TypeScript grammar
//! is a strict superset of JavaScript, so plain `.js`/`.mjs`/`.cjs` parse
//! fine through it; `.tsx`/`.jsx` use the TSX dialect because plain TS would
//! mis-parse JSX angle brackets.
//!
//! Symbols are mapped onto the existing `CodeKind` variants:
//!
//! - `function` declaration / arrow `const x = () =>` / function expression → `Fn`
//! - `class` (incl. abstract) → `Struct`
//! - `interface` → `Trait`
//! - `type` alias → `TypeAlias`
//! - `enum` → `Enum`
//! - `const NAME =` (UPPER_SNAKE only) → `Const`
//!
//! Edges come from `import` declarations and dynamic `import()` / `require()`
//! call expressions.

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

pub fn parse_ts_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    let lang = pick_language(path);
    parse_ts_content_with(&content, &rel, lang)
}

pub fn parse_ts_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let lang = pick_language(Path::new(rel_path));
    parse_ts_content_with(content, rel_path, lang)
}

fn parse_ts_content_with(
    content: &str,
    rel_path: &str,
    lang: TsDialect,
) -> (Vec<CodeNode>, Vec<Edge>) {
    let module = rel_to_module(rel_path);
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    if let Some(tree) = parse_tree(content, lang) {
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

#[derive(Copy, Clone)]
enum TsDialect {
    Typescript,
    Tsx,
}

fn pick_language(path: &Path) -> TsDialect {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("tsx" | "jsx") => TsDialect::Tsx,
        _ => TsDialect::Typescript,
    }
}

fn parse_tree(content: &str, lang: TsDialect) -> Option<Tree> {
    let mut parser = Parser::new();
    let language = match lang {
        TsDialect::Typescript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        TsDialect::Tsx => tree_sitter_typescript::LANGUAGE_TSX,
    };
    parser.set_language(&language.into()).ok()?;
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
        "function_declaration" | "generator_function_declaration" => {
            emit_named(node, CodeKind::Fn, content, module, rel_path, nodes, seen);
        }
        "class_declaration" | "abstract_class_declaration" => {
            emit_named(
                node,
                CodeKind::Struct,
                content,
                module,
                rel_path,
                nodes,
                seen,
            );
        }
        "interface_declaration" => {
            emit_named(
                node,
                CodeKind::Trait,
                content,
                module,
                rel_path,
                nodes,
                seen,
            );
        }
        "type_alias_declaration" => {
            emit_named(
                node,
                CodeKind::TypeAlias,
                content,
                module,
                rel_path,
                nodes,
                seen,
            );
        }
        "enum_declaration" => {
            emit_named(node, CodeKind::Enum, content, module, rel_path, nodes, seen);
        }
        "variable_declarator" => {
            emit_variable_declarator(node, content, module, rel_path, nodes, seen);
        }
        "import_statement" => {
            if let Some(target) = node
                .child_by_field_name("source")
                .and_then(|n| string_text(&n, content))
            {
                push_import(edges, file_id, target);
            }
        }
        "call_expression" => {
            handle_call_import(node, content, file_id, edges);
        }
        _ => {}
    }
}

fn emit_named(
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
    let Some(name) = node.utf8_text_at(content, &name_node) else {
        return;
    };
    push_node(name, kind, node, content, module, rel_path, nodes, seen);
}

fn emit_variable_declarator(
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
    if name_node.kind() != "identifier" {
        return;
    }
    let Some(name) = content.get(name_node.byte_range()) else {
        return;
    };
    let value = node.child_by_field_name("value");
    let kind = match value.as_ref().map(Node::kind) {
        Some("arrow_function" | "function_expression") => CodeKind::Fn,
        _ if is_upper_snake(name) => CodeKind::Const,
        _ => return,
    };
    push_node(name, kind, node, content, module, rel_path, nodes, seen);
}

fn handle_call_import(node: &Node, content: &str, file_id: &NodeId, edges: &mut Vec<Edge>) {
    let Some(func) = node.child_by_field_name("function") else {
        return;
    };
    let Some(func_text) = content.get(func.byte_range()) else {
        return;
    };
    if func_text != "require" && func_text != "import" {
        return;
    }
    let Some(args) = node.child_by_field_name("arguments") else {
        return;
    };
    let mut cursor = args.walk();
    for child in args.children(&mut cursor) {
        if child.kind() == "string"
            && let Some(target) = string_text(&child, content)
        {
            push_import(edges, file_id, target);
            return;
        }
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
    let vis = if sig.contains("export ") {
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

fn string_text(node: &Node, content: &str) -> Option<String> {
    if node.kind() != "string" {
        return None;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "string_fragment" {
            return content.get(child.byte_range()).map(|s| s.to_string());
        }
    }
    // Empty literal (`""`) has no string_fragment child.
    Some(String::new())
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

fn is_upper_snake(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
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
    // Reject single-char names — matches the regex's `{1,}` (at least 2 chars).
    name.len() >= 2
}

fn rel_to_module(rel: &str) -> String {
    let stem = rel
        .trim_end_matches(".tsx")
        .trim_end_matches(".jsx")
        .trim_end_matches(".mjs")
        .trim_end_matches(".cjs")
        .trim_end_matches(".ts")
        .trim_end_matches(".js");
    stem.replace('/', "::").replace('-', "_")
}

// Helper extension for cheap byte-range lookup with a parent-content lifetime.
trait Utf8TextAt {
    fn utf8_text_at<'a>(&self, content: &'a str, target: &Node<'_>) -> Option<&'a str>;
}

impl<'a> Utf8TextAt for Node<'a> {
    fn utf8_text_at<'b>(&self, content: &'b str, target: &Node<'_>) -> Option<&'b str> {
        content.get(target.byte_range())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_function_and_class() {
        let src = r#"
            export function greet(name: string): string {
                return `hi ${name}`;
            }

            export class Greeter {
                greet(name: string) {}
            }

            export const ANSWER = 42;
            export type Result<T> = { ok: T };
            export interface Storage { read(): string }
            export enum Color { Red, Blue }
        "#;
        let (nodes, _edges) = parse_ts_content(src, "src/lib.ts");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"greet"), "got: {:?}", names);
        assert!(names.contains(&"Greeter"));
        assert!(names.contains(&"ANSWER"));
        assert!(names.contains(&"Result"));
        assert!(names.contains(&"Storage"));
        assert!(names.contains(&"Color"));
    }

    #[test]
    fn extracts_arrow_function() {
        let src = "export const add = (a: number, b: number) => a + b;\n";
        let (nodes, _) = parse_ts_content(src, "x.ts");
        assert!(
            nodes
                .iter()
                .any(|n| n.name == "add" && n.kind == CodeKind::Fn)
        );
    }

    #[test]
    fn extracts_imports() {
        let src = r#"
            import React from "react";
            import { useState } from 'react';
            import * as path from "node:path";
            const fs = require("fs");
            const lazy = await import('./lazy');
        "#;
        let (_, edges) = parse_ts_content(src, "x.ts");
        let targets: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(targets.contains(&"react"));
        assert!(targets.contains(&"node:path"));
        assert!(targets.contains(&"fs"));
        assert!(targets.contains(&"./lazy"));
    }

    #[test]
    fn skips_lowercase_const() {
        // Lowercase const are usually local config; we only index UPPER_SNAKE.
        let src = "const port = 3000;\n";
        let (nodes, _) = parse_ts_content(src, "x.ts");
        assert!(nodes.iter().all(|n| n.name != "port"));
    }
}
