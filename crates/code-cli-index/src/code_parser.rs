//! tree-sitter Rust symbol + edge extractor.
//!
//! Walks the CST emitted by `tree-sitter-rust` to extract code symbols
//! (`fn` / `struct` / `enum` / `trait` / `impl` / `mod` / `type` / `const` /
//! `static`) at any nesting depth. The CST handles attributes, generics,
//! macros, and string-literal contexts that the previous regex passes had to
//! sidestep manually.
//!
//! `ImportsFrom` edges still flow through `use_parser.rs` because its
//! balanced-brace expansion already passes the regression suite verbatim.

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};
use crate::use_parser::{expand_use_path, extract_use_paths, strip_string_literals};

// ── Public parsing entry point ─────────────────────────────────

/// Parse a single `.rs` file and return `(nodes, edges)`.
///
/// Returns `(vec![], vec![])` on read or UTF-8 error (partial-failure
/// isolation: one broken file does not poison the index).
pub fn parse_rust_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_content(&content, &rel)
}

/// Dispatch to the right per-language extractor based on `path`'s extension.
///
/// Supported: Rust, TypeScript/JavaScript (`.ts`/`.tsx`/`.js`/`.jsx`/`.mjs`/`.cjs`),
/// Python (`.py`/`.pyi`), Go (`.go`), Java (`.java`), JSP (`.jsp`/`.jspx`),
/// XML / MyBatis mappers (`.xml`). Unsupported extensions return empty
/// `(nodes, edges)` — the file is silently skipped, never poisoning the
/// index.
pub fn parse_source_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("rs") => parse_rust_file(path, root),
        Some("ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs") => {
            crate::ts_parser::parse_ts_file(path, root)
        }
        Some("py" | "pyi") => crate::python_parser::parse_python_file(path, root),
        Some("go") => crate::go_parser::parse_go_file(path, root),
        Some("java") => crate::java_parser::parse_java_file(path, root),
        Some("jsp" | "jspx") => crate::jsp_parser::parse_jsp_file(path, root),
        Some("xml") => crate::xml_parser::parse_xml_file(path, root),
        _ => (Vec::new(), Vec::new()),
    }
}

/// Parse Rust source text directly (used in tests).
pub fn parse_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let module = rel_path_to_module(rel_path);
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    if let Some(tree) = parse_tree(content) {
        walk_node(
            &tree.root_node(),
            content,
            &module,
            rel_path,
            &mut nodes,
            &mut edges,
            &mut seen,
        );
    }

    extract_import_edges(content, rel_path, &mut edges);
    (nodes, edges)
}

// ── Tree-sitter walk ──────────────────────────────────────────

fn parse_tree(content: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    parser.parse(content, None)
}

/// Recursively walk every CST node so that nested items (impl methods,
/// inner modules) are emitted just like the regex pass did via its
/// `(?m)^[ \t]*` anchor.
fn walk_node(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    handle_node(node, content, module, rel_path, nodes, edges, seen);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_node(&child, content, module, rel_path, nodes, edges, seen);
    }
}

fn handle_node(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let kind = match node.kind() {
        "function_item" | "function_signature_item" => CodeKind::Fn,
        "struct_item" | "union_item" => CodeKind::Struct,
        "enum_item" => CodeKind::Enum,
        "trait_item" => CodeKind::Trait,
        "mod_item" => CodeKind::Mod,
        "type_item" => CodeKind::TypeAlias,
        "const_item" => CodeKind::Const,
        "static_item" => CodeKind::Static,
        "impl_item" => {
            handle_impl(node, content, module, rel_path, nodes, edges, seen);
            return;
        }
        _ => return,
    };
    emit_named(node, kind, content, module, rel_path, nodes, seen);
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
    let Some(name) = node_text(&name_node, content) else {
        return;
    };
    if !seen.insert((name.to_string(), format!("{:?}", kind))) {
        return;
    }
    nodes.push(make_code_node_from_ts(
        node,
        name.to_string(),
        module,
        rel_path,
        kind,
        content,
    ));
}

fn handle_impl(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let Some(type_node) = node.child_by_field_name("type") else {
        return;
    };
    let Some(self_type) = identifier_of(&type_node, content) else {
        return;
    };

    if seen.insert((self_type.clone(), "Impl".to_string())) {
        nodes.push(make_code_node_from_ts(
            node,
            self_type.clone(),
            module,
            rel_path,
            CodeKind::Impl,
            content,
        ));
    }

    if let Some(trait_node) = node.child_by_field_name("trait")
        && let Some(trait_name) = identifier_of(&trait_node, content)
    {
        let edge = Edge {
            source: format!("{}::{}", module, self_type),
            target: trait_name,
            relation: Relation::ImplementsTrait,
        };
        if !edges.contains(&edge) {
            edges.push(edge);
        }
    }
}

/// Extract a bare type-identifier from a possibly-wrapped `_type` node.
///
/// `impl Trait for Type` and `impl Type<Generic>` shapes both reduce to the
/// outer identifier, mirroring the regex parser's `cap[1].split('<').next()`
/// trick.
fn identifier_of(node: &Node, content: &str) -> Option<String> {
    match node.kind() {
        "type_identifier" | "identifier" => node_text(node, content).map(|s| s.to_string()),
        "generic_type" => node
            .child_by_field_name("type")
            .and_then(|n| identifier_of(&n, content)),
        "scoped_type_identifier" | "scoped_identifier" => node
            .child_by_field_name("name")
            .and_then(|n| node_text(&n, content))
            .map(|s| s.to_string()),
        _ => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if let Some(s) = identifier_of(&child, content) {
                    return Some(s);
                }
            }
            None
        }
    }
}

fn node_text<'a>(node: &Node<'_>, content: &'a str) -> Option<&'a str> {
    content.get(node.byte_range())
}

fn make_code_node_from_ts(
    node: &Node,
    name: String,
    module: &str,
    rel_path: &str,
    kind: CodeKind,
    content: &str,
) -> CodeNode {
    let byte_pos = node.start_byte();
    let line_no = node.start_position().row + 1;
    let sig = first_line_at(content, byte_pos);
    let vis = detect_visibility(&sig);
    CodeNode {
        id: format!("{}::{}", module, name),
        name,
        parent_module: module.to_string(),
        kind,
        path: rel_path.to_string(),
        line: line_no,
        signature: sig,
        visibility: vis,
        tags: Vec::new(),
        edges: Vec::new(),
    }
}

// ── Import edges (unchanged) ──────────────────────────────────

fn extract_import_edges(content: &str, rel_path: &str, edges: &mut Vec<Edge>) {
    let stripped = strip_string_literals(content);
    let file_id: NodeId = rel_path.to_string();
    for path_str in extract_use_paths(&stripped) {
        for target in expand_use_path(&path_str) {
            let edge = Edge {
                source: file_id.clone(),
                target,
                relation: Relation::ImportsFrom,
            };
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────

fn rel_path_to_module(rel: &str) -> String {
    rel.trim_end_matches(".rs")
        .replace('/', "::")
        .replace('-', "_")
}

fn first_line_at(content: &str, byte_pos: usize) -> String {
    let slice = &content[byte_pos..];
    slice.lines().next().unwrap_or("").trim().to_string()
}

fn detect_visibility(sig: &str) -> Visibility {
    let s = sig.trim();
    if s.starts_with("pub(crate)") {
        Visibility::PubCrate
    } else if s.starts_with("pub(super)") {
        Visibility::PubSuper
    } else if s.starts_with("pub") {
        Visibility::Public
    } else {
        Visibility::Private
    }
}

#[cfg(test)]
#[path = "code_parser_tests.rs"]
mod tests;
