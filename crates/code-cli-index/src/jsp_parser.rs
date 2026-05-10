//! JSP regex import + declaration extractor.
//!
//! JSP files are a hybrid of Java and HTML. We extract:
//!
//! - `<%@ page import="x.y.Z, a.b.C" %>` → one `ImportsFrom` edge per class.
//! - `<%@ include file="header.jsp" %>` and `<jsp:include page="..." />`
//!   → `ImportsFrom` edge to the included path.
//! - `<%@ taglib uri="..." prefix="..." %>` → `ImportsFrom` edge to `uri`.
//! - `<%! Type method(args) { ... %>` JSP declarations → `Fn` nodes.
//!
//! JSP files don't have a real "module" — we use the relative file path
//! transformed into a `::`-separated identifier as the parent module.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

fn re_compile(pat: &'static str) -> &'static Regex {
    static MAP: OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, &'static Regex>>,
    > = OnceLock::new();
    let m = MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(map) = m.lock()
        && let Some(r) = map.get(pat)
    {
        return r;
    }
    let leaked: &'static Regex =
        Box::leak(Box::new(Regex::new(pat).unwrap_or_else(|_| {
            unreachable!("invalid hardcoded JSP regex: {pat}")
        })));
    if let Ok(mut map) = m.lock() {
        map.insert(pat, leaked);
    }
    leaked
}

pub fn parse_jsp_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_jsp_content(&content, &rel)
}

pub fn parse_jsp_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let line_starts = build_line_starts(content);
    let module = rel_to_module(rel_path);
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    extract_jsp_imports(content, rel_path, &mut edges);
    extract_jsp_declarations(
        content,
        &line_starts,
        &module,
        rel_path,
        &mut nodes,
        &mut seen,
    );

    (nodes, edges)
}

fn extract_jsp_imports(content: &str, rel_path: &str, edges: &mut Vec<Edge>) {
    // <%@ page ... import="a.b.C, x.y.Z" ... %>  (single or double quotes; multi-line allowed)
    let page_import =
        re_compile(r#"(?is)<%@\s*page\b[^%]*?\bimport\s*=\s*["']([^"']+)["'][^%]*?%>"#);
    // <%@ include file="x.jsp" %>
    let include = re_compile(r#"(?is)<%@\s*include\b[^%]*?\bfile\s*=\s*["']([^"']+)["'][^%]*?%>"#);
    // <%@ taglib uri="..." prefix="..." %>
    let taglib = re_compile(r#"(?is)<%@\s*taglib\b[^%]*?\buri\s*=\s*["']([^"']+)["'][^%]*?%>"#);
    // <jsp:include page="..." />
    let jsp_include =
        re_compile(r#"(?is)<jsp:include\b[^>]*?\bpage\s*=\s*["']([^"']+)["'][^>]*?/?>"#);
    // <jsp:directive.page import="..." />  (XML-style directive)
    let xml_page_import =
        re_compile(r#"(?is)<jsp:directive\.page\b[^>]*?\bimport\s*=\s*["']([^"']+)["'][^>]*?/?>"#);

    let file_id: NodeId = rel_path.to_string();
    let mut emit = |target: String| {
        let edge = Edge {
            source: file_id.clone(),
            target,
            relation: Relation::ImportsFrom,
        };
        if !edges.contains(&edge) {
            edges.push(edge);
        }
    };

    // Helper that splits a comma-list in a JSP import attribute.
    let mut emit_imports_attr = |attr: &str| {
        for item in attr.split(',') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                emit(trimmed.to_string());
            }
        }
    };

    for cap in page_import.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            emit_imports_attr(m.as_str());
        }
    }
    for cap in xml_page_import.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            emit_imports_attr(m.as_str());
        }
    }
    for cap in include.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            emit(m.as_str().to_string());
        }
    }
    for cap in taglib.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            emit(m.as_str().to_string());
        }
    }
    for cap in jsp_include.captures_iter(content) {
        if let Some(m) = cap.get(1) {
            emit(m.as_str().to_string());
        }
    }
}

/// Pull `Fn` nodes out of `<%! ... %>` declaration blocks.
fn extract_jsp_declarations(
    content: &str,
    line_starts: &[usize],
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let block_re = re_compile(r"(?is)<%!\s*(.*?)\s*%>");
    let method_re = re_compile(
        r"(?m)(?:public|protected|private|static|final|synchronized|abstract|native)?\s*[A-Za-z_][A-Za-z0-9_<>.\[\], ]*\s+([A-Za-z_][A-Za-z0-9_]*)\s*\([^)]*\)\s*(?:throws\s+[A-Za-z_][A-Za-z0-9_., ]+)?\s*\{",
    );
    const RESERVED: &[&str] = &[
        "if",
        "for",
        "while",
        "switch",
        "catch",
        "synchronized",
        "return",
        "do",
        "try",
        "else",
        "new",
    ];
    for block in block_re.captures_iter(content) {
        let Some(body) = block.get(1) else { continue };
        let body_offset = body.start();
        for cap in method_re.captures_iter(body.as_str()) {
            let (Some(m), Some(name_m)) = (cap.get(0), cap.get(1)) else {
                continue;
            };
            let name = name_m.as_str();
            if RESERVED.contains(&name) {
                continue;
            }
            // Translate the inner offset back to a content offset for line number lookup.
            let line_no = byte_to_line(line_starts, body_offset + m.start());
            let key = (name.to_string(), format!("{:?}", CodeKind::Fn));
            if !seen.insert(key) {
                continue;
            }
            nodes.push(CodeNode {
                id: format!("{}::{}", module, name),
                name: name.to_string(),
                parent_module: module.to_string(),
                kind: CodeKind::Fn,
                path: rel_path.to_string(),
                line: line_no,
                signature: m
                    .as_str()
                    .split('\n')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                visibility: Visibility::Public,
                tags: Vec::new(),
                edges: Vec::new(),
            });
        }
    }
}

fn build_line_starts(content: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(content.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

fn byte_to_line(line_starts: &[usize], byte: usize) -> usize {
    line_starts.partition_point(|&s| s <= byte)
}

fn rel_to_module(rel: &str) -> String {
    let stem = rel.trim_end_matches(".jspx").trim_end_matches(".jsp");
    stem.replace('/', "::").replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_page_imports() {
        let src = r#"
<%@ page import="java.util.List, java.util.Map" %>
<%@ page import="com.example.User" %>
<html><body>hello</body></html>
"#;
        let (_, edges) = parse_jsp_content(src, "WEB-INF/views/home.jsp");
        let imports: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(imports.contains(&"java.util.List"));
        assert!(imports.contains(&"java.util.Map"));
        assert!(imports.contains(&"com.example.User"));
    }

    #[test]
    fn extracts_include_and_taglib() {
        let src = r#"
<%@ taglib uri="http://java.sun.com/jsp/jstl/core" prefix="c" %>
<%@ include file="header.jsp" %>
<jsp:include page="footer.jsp" />
"#;
        let (_, edges) = parse_jsp_content(src, "page.jsp");
        let imports: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
        assert!(imports.contains(&"http://java.sun.com/jsp/jstl/core"));
        assert!(imports.contains(&"header.jsp"));
        assert!(imports.contains(&"footer.jsp"));
    }

    #[test]
    fn extracts_method_declaration() {
        let src = r#"
<%@ page import="java.util.*" %>
<%!
    public String formatName(String first, String last) {
        return first + " " + last;
    }

    private int counter() { return 0; }
%>
<html>${formatName("a", "b")}</html>
"#;
        let (nodes, _) = parse_jsp_content(src, "x.jsp");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"formatName"));
        assert!(names.contains(&"counter"));
        // No method extraction outside <%! ... %>.
        assert!(!names.contains(&"if"));
    }
}
