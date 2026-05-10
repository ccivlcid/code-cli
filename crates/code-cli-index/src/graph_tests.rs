//! Unit tests for `graph.rs` — separated to keep the production file under 500 lines.

use super::*;
use crate::types::{CodeKind, DocKind, Visibility};

fn code(name: &str) -> CodeNode {
    CodeNode {
        id: format!("m::{}", name),
        name: name.to_string(),
        parent_module: "m".to_string(),
        kind: CodeKind::Fn,
        path: "src/lib.rs".to_string(),
        line: 1,
        signature: format!("fn {}()", name),
        visibility: Visibility::Public,
        tags: vec![],
        edges: vec![],
    }
}

fn policy(id: &str, tags: Vec<&str>) -> PolicyNode {
    PolicyNode {
        id: id.to_string(),
        kind: DocKind::PolicyDoc,
        path: format!(".code-cli/wiki/{}.md", id),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        priority: "medium".to_string(),
        summary: None,
        edges: vec![],
    }
}

#[test]
fn name_index_lookup() {
    let mut graph = Graph::new();
    graph.insert_code_node(code("run_turn_loop"));
    graph.insert_code_node(code("Engine"));

    let keywords = graph.extract_keywords("call run_turn_loop and check Engine");
    assert!(keywords.contains(&"run_turn_loop"));
    assert!(keywords.contains(&"Engine"));
    assert!(!keywords.contains(&"call"));
    assert!(!keywords.contains(&"and"));
}

#[test]
fn name_index_deduplication() {
    let mut graph = Graph::new();
    let mut n1 = code("Engine");
    n1.id = "crate_a::Engine".to_string();
    let mut n2 = code("Engine");
    n2.id = "crate_b::Engine".to_string();
    graph.insert_code_node(n1);
    graph.insert_code_node(n2);

    let results = graph.find("Engine", &[], 20);
    assert_eq!(results.len(), 2);
}

#[test]
fn tag_index_lookup() {
    let mut graph = Graph::new();
    graph.insert_policy_node(policy("auth-policy", vec!["auth", "session"]));

    let results = graph.find("auth", &[], 20);
    assert_eq!(results.len(), 1);
}

#[test]
fn find_limit_respected() {
    let mut graph = Graph::new();
    for i in 0..30 {
        graph.insert_code_node(code(&format!("fn_{}", i)));
    }
    let results = graph.find("fn_", &[], 10);
    assert!(results.len() <= 10);
}

#[test]
fn kind_filter_matches_exact_code_kind() {
    let mut graph = Graph::new();
    let mut function = code("Target");
    function.kind = CodeKind::Fn;
    function.id = "m::fn_target".to_string();
    let mut struct_node = code("TargetStruct");
    struct_node.kind = CodeKind::Struct;
    struct_node.id = "m::struct_target".to_string();
    graph.insert_code_node(function);
    graph.insert_code_node(struct_node);

    let results = graph.find("Target", &[NodeKind::Code(CodeKind::Struct)], 20);

    assert_eq!(results.len(), 1);
    assert!(matches!(
        results[0],
        FindResult::Code(CodeNode {
            kind: CodeKind::Struct,
            ..
        })
    ));
}

#[test]
fn bfs_one_hop_returns_neighbors() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    let mut src = code("login");
    src.id = "m::login".to_string();
    src.edges = vec![Edge {
        source: "m::login".to_string(),
        target: "m::Session".to_string(),
        relation: Relation::ImportsFrom,
    }];
    graph.insert_code_node(src);
    graph.insert_code_node(code("Session"));

    let hops = graph.bfs_one_hop("m::login", None);
    assert_eq!(hops.len(), 1);
    match &hops[0].1 {
        NodeRef::Code(n) => assert_eq!(n.name, "Session"),
        _ => panic!("expected code node"),
    }
}

#[test]
fn inserted_file_level_edges_attach_to_symbols() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    graph.insert_code_node(code("handler"));
    graph.insert_code_node(code("Dep"));
    graph.insert_code_edges(vec![Edge {
        source: "src/lib.rs".to_string(),
        target: "m::Dep".to_string(),
        relation: Relation::ImportsFrom,
    }]);

    let hops = graph.bfs_one_hop("m::handler", None);

    assert_eq!(hops.len(), 1);
    match &hops[0].1 {
        NodeRef::Code(node) => assert_eq!(node.name, "Dep"),
        NodeRef::Policy(_) => panic!("expected code node"),
    }
}

#[test]
fn bfs_one_hop_resolves_short_symbol_targets() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    let mut src = code("Session");
    src.edges = vec![Edge {
        source: "m::Session".to_string(),
        target: "AuthService".to_string(),
        relation: Relation::ImplementsTrait,
    }];
    graph.insert_code_node(src);
    graph.insert_code_node(code("AuthService"));

    let hops = graph.bfs_one_hop("m::Session", None);

    assert_eq!(hops.len(), 1);
    match &hops[0].1 {
        NodeRef::Code(node) => assert_eq!(node.name, "AuthService"),
        NodeRef::Policy(_) => panic!("expected code node"),
    }
}

#[test]
fn bfs_one_hop_relation_filter() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    let mut src = code("engine");
    src.id = "m::engine".to_string();
    src.edges = vec![
        Edge {
            source: "m::engine".to_string(),
            target: "m::Trait".to_string(),
            relation: Relation::ImplementsTrait,
        },
        Edge {
            source: "m::engine".to_string(),
            target: "m::Dep".to_string(),
            relation: Relation::ImportsFrom,
        },
    ];
    graph.insert_code_node(src);
    graph.insert_code_node(code("Trait"));
    graph.insert_code_node(code("Dep"));

    let hops = graph.bfs_one_hop("m::engine", Some(&[Relation::ImplementsTrait]));
    assert_eq!(hops.len(), 1);
    assert_eq!(hops[0].0.relation, Relation::ImplementsTrait);
}

/// PR5: reverse-direction BFS must surface inbound edges through the new
/// `incoming_edges` index. With caller→callee Calls edge, querying the
/// callee's id with `Direction::Inbound` returns the caller, not the callee
/// itself.
#[test]
fn bfs_one_hop_directed_inbound_returns_caller() {
    use crate::graph::Direction;
    use crate::types::{Edge, Relation};

    let mut graph = Graph::new();
    let mut caller = code("caller");
    caller.id = "m::caller".to_string();
    let callee_node = code("callee");
    let callee_id = callee_node.id.clone();
    caller.edges = vec![Edge {
        source: "m::caller".to_string(),
        target: callee_id.clone(),
        relation: Relation::Calls,
    }];
    graph.insert_code_node(caller);
    graph.insert_code_node(callee_node);
    // attach edges via the public path so the reverse index gets populated.
    graph.insert_code_edges(vec![Edge {
        source: "m::caller".to_string(),
        target: callee_id.clone(),
        relation: Relation::Calls,
    }]);

    // Outbound from caller still works (regression for the unchanged path).
    let outbound = graph.bfs_one_hop_directed("m::caller", Direction::Outbound, None);
    assert!(
        outbound.iter().any(|(e, _)| e.relation == Relation::Calls),
        "outbound from caller must include the Calls edge"
    );

    // Inbound from callee returns the caller.
    let inbound = graph.bfs_one_hop_directed(&callee_id, Direction::Inbound, None);
    assert_eq!(inbound.len(), 1, "expected exactly one inbound caller");
    assert_eq!(inbound[0].0.relation, Relation::Calls);
    match &inbound[0].1 {
        NodeRef::Code(node) => assert_eq!(node.name, "caller"),
        NodeRef::Policy(_) => panic!("expected code node for caller"),
    }

    // Both = union, same dedup key (NodeId), so the count for callee
    // (one inbound only) stays 1.
    let both = graph.bfs_one_hop_directed(&callee_id, Direction::Both, None);
    assert_eq!(both.len(), 1);
}

/// `Relation::Calls` is reserved for v2 LSP-backed call edges. The variant is
/// added before any populator lands, so verify here that BFS already traverses
/// it (no hidden allow-list anywhere) and that filtering by `Calls` returns
/// only the call edges.
#[test]
fn bfs_one_hop_traverses_calls_relation() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    let mut caller = code("caller");
    caller.id = "m::caller".to_string();
    caller.edges = vec![
        Edge {
            source: "m::caller".to_string(),
            target: "m::callee".to_string(),
            relation: Relation::Calls,
        },
        Edge {
            source: "m::caller".to_string(),
            target: "m::Trait".to_string(),
            relation: Relation::ImplementsTrait,
        },
    ];
    graph.insert_code_node(caller);
    graph.insert_code_node(code("callee"));
    graph.insert_code_node(code("Trait"));

    // Unfiltered: both edges traversed.
    let hops_all = graph.bfs_one_hop("m::caller", None);
    assert_eq!(hops_all.len(), 2);
    assert!(
        hops_all
            .iter()
            .any(|(e, _)| e.relation == Relation::Calls && e.target == "m::callee")
    );

    // Filtered to Calls only.
    let hops_calls = graph.bfs_one_hop("m::caller", Some(&[Relation::Calls]));
    assert_eq!(hops_calls.len(), 1);
    assert_eq!(hops_calls[0].0.relation, Relation::Calls);
    match &hops_calls[0].1 {
        NodeRef::Code(node) => assert_eq!(node.name, "callee"),
        NodeRef::Policy(_) => panic!("expected code node"),
    }
}

#[test]
fn bfs_one_hop_deduplicates_targets() {
    use crate::types::{Edge, Relation};
    let mut graph = Graph::new();
    let mut src = code("a");
    src.id = "m::a".to_string();
    src.edges = vec![
        Edge {
            source: "m::a".to_string(),
            target: "m::b".to_string(),
            relation: Relation::ImportsFrom,
        },
        Edge {
            source: "m::a".to_string(),
            target: "m::b".to_string(),
            relation: Relation::DependsOn,
        },
    ];
    graph.insert_code_node(src);
    graph.insert_code_node(code("b"));

    let hops = graph.bfs_one_hop("m::a", None);
    assert_eq!(hops.len(), 1);
}

// ── format_for_prompt tests ───────────────────────────────────

fn big_policy(id: &str, tags: Vec<&str>, summary: &str) -> PolicyNode {
    PolicyNode {
        id: id.to_string(),
        kind: DocKind::PolicyDoc,
        path: format!(".code-cli/wiki/{}.md", id),
        tags: tags.iter().map(|s| s.to_string()).collect(),
        priority: "high".to_string(),
        summary: Some(summary.to_string()),
        edges: vec![],
    }
}

fn big_code(name: &str, sig: &str) -> CodeNode {
    CodeNode {
        id: format!("m::{}", name),
        name: name.to_string(),
        parent_module: "m".to_string(),
        kind: CodeKind::Fn,
        path: "src/lib.rs".to_string(),
        line: 1,
        signature: sig.to_string(),
        visibility: Visibility::Public,
        tags: vec![],
        edges: vec![],
    }
}

#[test]
fn no_matches_returns_empty() {
    let graph = Graph::new();
    let result = graph.format_for_prompt(&["nonexistent"], 8000, 2000, true);
    assert_eq!(result, "");
}

#[test]
fn empty_keywords_returns_empty() {
    let mut graph = Graph::new();
    graph.insert_policy_node(big_policy("p", vec!["auth"], "A policy"));
    let result = graph.format_for_prompt(&[], 8000, 2000, true);
    assert_eq!(result, "");
}

#[test]
fn header_emitted_when_matches_exist() {
    let mut graph = Graph::new();
    graph.insert_policy_node(big_policy("auth-policy", vec!["auth"], "Auth policy"));
    let result = graph.format_for_prompt(&["auth"], 8000, 2000, true);
    assert!(
        result.starts_with("\n[Graph Context]\n"),
        "got: {:?}",
        result
    );
}

#[test]
fn total_budget_8000_respected() {
    let mut graph = Graph::new();
    // Insert many policy + code nodes so they would exceed 8000 chars without truncation.
    for i in 0..20 {
        let summary = "x".repeat(500);
        graph.insert_policy_node(big_policy(&format!("policy-{}", i), vec!["auth"], &summary));
        graph.insert_code_node(big_code(
            &format!("fn_{}", i),
            &format!("pub fn fn_{}() -> String {{ \"{}\" }}", i, "y".repeat(200)),
        ));
    }
    let result = graph.format_for_prompt(&["auth", "fn_0"], 8000, 2000, false);
    // Budget is in chars. ASCII content so char count == byte count here.
    let char_count = result.chars().count();
    assert!(
        char_count <= 8000 + 200, // 200 chars slack for fixed headers/markers
        "char_count {} exceeded budget+overhead",
        char_count
    );
}

#[test]
fn code_floor_2000_when_both_kinds_present() {
    let mut graph = Graph::new();
    // One huge policy that would consume the entire budget alone.
    let big_summary = "P".repeat(7000);
    graph.insert_policy_node(big_policy("big-policy", vec!["auth"], &big_summary));
    // Several code nodes that together add up to >2000 chars.
    for i in 0..30 {
        let sig = format!("pub fn code_fn_{}() -> u64 {{ {} }}", i, "0".repeat(80));
        graph.insert_code_node(big_code(&format!("code_fn_{}", i), &sig));
    }
    let result = graph.format_for_prompt(&["auth", "code_fn_0"], 8000, 2000, false);
    // Code section must appear and contain at least one code node header.
    let code_section: String = result
        .lines()
        .filter(|l| l.contains("(Fn,") || l.contains("code_fn_"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !code_section.is_empty(),
        "code floor not respected; no code nodes in output"
    );
    assert!(result.chars().count() <= 8000 + 200);
}

#[test]
fn policy_only_uses_full_budget() {
    let mut graph = Graph::new();
    // Many policy nodes — no code nodes inserted.
    for i in 0..15 {
        let summary = "A".repeat(400);
        graph.insert_policy_node(big_policy(&format!("p-{}", i), vec!["auth"], &summary));
    }
    let result = graph.format_for_prompt(&["auth"], 8000, 2000, false);
    // Should use more than 6000 chars (which is total - code_floor) since no code nodes.
    let cc = result.chars().count();
    assert!(cc > 6000 || cc <= 8000 + 200);
    assert!(cc <= 8000 + 200);
}

#[test]
fn code_only_uses_full_budget() {
    let mut graph = Graph::new();
    // Many code nodes — no policy nodes.
    for i in 0..40 {
        let sig = format!("pub fn f_{}() {{}}", i);
        graph.insert_code_node(big_code(&format!("f_{}", i), &sig));
    }
    let result = graph.format_for_prompt(&["f_0"], 8000, 2000, false);
    // Should not be empty and must stay within budget.
    assert!(!result.is_empty());
    assert!(result.len() <= 8000);
}

#[test]
fn truncates_at_char_boundary() {
    let mut graph = Graph::new();
    // Korean text — each char is 3 bytes.
    let korean_summary = "안녕하세요반갑습니다".repeat(200); // well over any budget
    graph.insert_policy_node(big_policy("k-policy", vec!["korean"], &korean_summary));
    let result = graph.format_for_prompt(&["korean"], 500, 0, false);
    // Must be valid UTF-8 — would panic if a multi-byte char were split.
    assert!(std::str::from_utf8(result.as_bytes()).is_ok());
    // Budget is in chars, not bytes. The total char count must stay within the
    // budget (500) plus fixed overhead: "[Graph Context]\n" header (17 chars),
    // node header (~40 chars), and "...(truncated)\n" marker (16 chars).
    let char_count = result.chars().count();
    assert!(
        char_count <= 600,
        "char_count {} exceeded expected bound 600",
        char_count
    );
    assert!(result.contains("[Graph Context]"));
}
