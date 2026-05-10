//! Cross-language smoke test: every shipped extractor (Rust, TS, Python, Go,
//! Java, JSP) feeds the same `Graph` via its own `parse_*_content` entry point,
//! and `Graph::find` reaches each language's symbols through the shared
//! `name_index`.
//!
//! This is the integration counterpart to the per-language unit tests in
//! `crates/code-cli-index/src/<lang>_parser.rs::tests` — those verify each parser in
//! isolation; this verifies they coexist correctly in a single graph and that
//! v3 (multi-language) is wired end-to-end.

use code_cli_index::{
    CodeNode, Edge, Graph, code_parser::parse_content, go_parser::parse_go_content,
    graph::FindResult, java_parser::parse_java_content, jsp_parser::parse_jsp_content,
    python_parser::parse_python_content, ts_parser::parse_ts_content,
};

type ParserFn = fn(&str, &str) -> (Vec<CodeNode>, Vec<Edge>);

const RUST_SRC: &str = r#"
pub fn rust_login() {}
pub struct RustSession;
"#;

const TS_SRC: &str = r#"
export function tsHandler() {}
export class TsService {}
"#;

const PYTHON_SRC: &str = r#"
def py_worker():
    pass

class PyJob:
    pass
"#;

const GO_SRC: &str = r#"
package svc
func GoServer() {}
type GoConn struct {}
"#;

const JAVA_SRC: &str = r#"
package com.x;
public class JavaController {
    public void javaHandle() {}
}
"#;

const JSP_SRC: &str = r#"
<%@ page language="java" %>
<%! public void jspHelper() {} %>
"#;

fn build_multi_language_graph() -> Graph {
    let mut graph = Graph::new();

    let inputs: &[(ParserFn, &str, &str)] = &[
        (parse_content, RUST_SRC, "src/rust_mod.rs"),
        (parse_ts_content, TS_SRC, "src/ts_mod.ts"),
        (parse_python_content, PYTHON_SRC, "src/py_mod.py"),
        (parse_go_content, GO_SRC, "pkg/svc/go_mod.go"),
        (
            parse_java_content,
            JAVA_SRC,
            "src/com/x/JavaController.java",
        ),
        (parse_jsp_content, JSP_SRC, "webapp/jsp_helper.jsp"),
    ];

    for (parser, src, rel_path) in inputs {
        let (nodes, _edges) = parser(src, rel_path);
        for node in nodes {
            graph.insert_code_node(node);
        }
    }

    graph
}

fn name_in_results(results: &[FindResult<'_>], name: &str) -> bool {
    results.iter().any(|r| match r {
        FindResult::Code(n) => n.name == name,
        FindResult::Policy(_) => false,
    })
}

#[test]
fn every_language_contributes_symbols() {
    let graph = build_multi_language_graph();

    // Each query is unique to one language so a single hit is unambiguous.
    let cases = [
        ("rust_login", "Rust"),
        ("tsHandler", "TypeScript"),
        ("py_worker", "Python"),
        ("GoServer", "Go"),
        ("javaHandle", "Java"),
        ("jspHelper", "JSP"),
    ];

    for (query, lang) in cases {
        let hits = graph.find(query, &[], 20);
        assert!(
            name_in_results(&hits, query),
            "{lang} parser must contribute symbol '{query}' to the shared graph; got {:?}",
            hits.iter()
                .map(|r| match r {
                    FindResult::Code(n) => n.name.clone(),
                    FindResult::Policy(n) => n.id.clone(),
                })
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn type_kinds_present_across_languages() {
    let graph = build_multi_language_graph();

    let want_struct = [
        "RustSession",
        "TsService",
        "PyJob",
        "GoConn",
        "JavaController",
    ];
    for name in want_struct {
        let hits = graph.find(name, &[], 20);
        let found = hits.iter().any(|r| {
            matches!(
                r,
                FindResult::Code(n) if n.name == name && n.kind == code_cli_index::CodeKind::Struct
            )
        });
        assert!(
            found,
            "expected Struct-kind node named {name} from one of the language parsers"
        );
    }
}
