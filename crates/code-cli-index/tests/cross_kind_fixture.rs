//! Integration test: cross-kind query against the v1-spike fixture.
//!
//! Fixture layout:
//!   tests/fixtures/v1-spike/src/auth.rs          — code symbols (login, Session, AuthService, …)
//!   tests/fixtures/v1-spike/.code-cli/wiki/auth-policy.md — policy doc with tags=[auth,session],
//!                                                            related=[fn_login, trait_AuthService]
//!
//! Test matrix (cross-kind acceptance tests, plan tests #6-#11):
//!   1. Query "auth" → auth-policy (tag hit) + code nodes (name scan).
//!   2. Query "login" → fn login (name hit).
//!   3. edge_traversal=true on "auth" → auth-policy brings ImplementsSpecIn edges to
//!      fn_login and trait_AuthService.

use std::path::Path;

use code_cli_index::{
    Graph, Relation, code_parser::parse_content, graph::FindResult,
    policy_parser::parse_policy_content,
};

// ── Fixture loader ─────────────────────────────────────────────

fn load_fixture_graph() -> Graph {
    let fixture_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("v1-spike");

    let mut graph = Graph::new();

    // Parse code file.
    let auth_rs = std::fs::read_to_string(fixture_root.join("src").join("auth.rs"))
        .expect("fixture src/auth.rs must exist");
    let (nodes, edges) = parse_content(&auth_rs, "src/auth.rs");
    // Attach edges to their source nodes.
    let mut node_map: std::collections::HashMap<String, code_cli_index::CodeNode> =
        nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
    for edge in edges {
        if let Some(node) = node_map.get_mut(&edge.source) {
            node.edges.push(edge);
        }
    }
    for node in node_map.into_values() {
        graph.insert_code_node(node);
    }

    // Parse policy file.
    let policy_path = fixture_root
        .join(".code-cli")
        .join("wiki")
        .join("auth-policy.md");
    let policy_content =
        std::fs::read_to_string(&policy_path).expect("fixture auth-policy.md must exist");
    if let Some(node) = parse_policy_content(&policy_content, &policy_path, &fixture_root) {
        graph.insert_policy_node(node);
    }

    graph
}

// ── Tests ──────────────────────────────────────────────────────

#[test]
fn query_auth_returns_policy_node() {
    let graph = load_fixture_graph();

    let results = graph.find("auth", &[], 20);
    let ids: Vec<&str> = results
        .iter()
        .map(|r| match r {
            FindResult::Policy(n) => n.id.as_str(),
            FindResult::Code(n) => n.id.as_str(),
        })
        .collect();

    assert!(
        ids.contains(&"auth-policy"),
        "query 'auth' must hit auth-policy via tag index; got {:?}",
        ids
    );
}

#[test]
fn query_login_returns_code_node() {
    let graph = load_fixture_graph();

    let results = graph.find("login", &[], 20);
    let found = results.iter().any(|r| match r {
        FindResult::Code(n) => n.name == "login",
        _ => false,
    });

    assert!(found, "query 'login' must return fn login code node");
}

#[test]
fn cross_kind_query_auth_returns_both_kinds() {
    let graph = load_fixture_graph();

    let results = graph.find("auth", &[], 20);
    let has_policy = results.iter().any(|r| matches!(r, FindResult::Policy(_)));
    let has_code = results.iter().any(|r| matches!(r, FindResult::Code(_)));

    assert!(
        has_policy,
        "query 'auth' must return at least one policy node"
    );
    assert!(
        has_code,
        "query 'auth' must return at least one code node (e.g. auth_mod or Session)"
    );
}

#[test]
fn bfs_one_hop_auth_policy_edge_traversal() {
    let graph = load_fixture_graph();

    // auth-policy has related: [src::auth::login, src::auth::AuthService]
    // which are actual node IDs in the graph.
    let hops = graph.bfs_one_hop("auth-policy", None);
    let targets: Vec<&str> = hops.iter().map(|(e, _)| e.target.as_str()).collect();

    assert!(
        targets.contains(&"src::auth::login"),
        "bfs_one_hop(auth-policy) must include src::auth::login; got {:?}",
        targets
    );
    assert!(
        targets.contains(&"src::auth::AuthService"),
        "bfs_one_hop(auth-policy) must include src::auth::AuthService; got {:?}",
        targets
    );
    for (edge, _) in &hops {
        assert_eq!(
            edge.relation,
            Relation::ImplementsSpecIn,
            "all edges from auth-policy must be ImplementsSpecIn"
        );
    }
}

#[test]
fn bfs_one_hop_with_relation_filter() {
    let graph = load_fixture_graph();

    // auth-policy edges are all ImplementsSpecIn; filter should match all.
    let hops_filtered = graph.bfs_one_hop("auth-policy", Some(&[Relation::ImplementsSpecIn]));
    let hops_unfiltered = graph.bfs_one_hop("auth-policy", None);

    assert_eq!(
        hops_filtered.len(),
        hops_unfiltered.len(),
        "filtered(ImplementsSpecIn) == unfiltered for auth-policy"
    );

    // Filter to a different relation type returns nothing.
    let hops_no_match = graph.bfs_one_hop("auth-policy", Some(&[Relation::ImportsFrom]));
    assert_eq!(
        hops_no_match.len(),
        0,
        "no ImportsFrom edges on policy node"
    );
}

#[test]
fn implements_trait_edge_present_in_fixture() {
    let graph = load_fixture_graph();

    // Session impl AuthService for Session → ImplementsTrait edge.
    // The edge source is `src::auth::Session` (module-qualified).
    let all_code: Vec<_> = graph.all_code_nodes().collect();
    let session_impl = all_code
        .iter()
        .find(|n| n.name == "Session" && n.kind == code_cli_index::CodeKind::Impl);

    assert!(
        session_impl.is_some(),
        "fixture must contain Session impl node"
    );

    let session_impl = session_impl.unwrap();
    let has_implements_trait = session_impl
        .edges
        .iter()
        .any(|e| e.relation == Relation::ImplementsTrait);
    assert!(
        has_implements_trait,
        "Session impl must have ImplementsTrait edge; edges: {:?}",
        session_impl.edges
    );
}

#[test]
fn bfs_hop_dedup_across_kinds() {
    let graph = load_fixture_graph();

    // Query a policy node then verify bfs_one_hop deduplicates repeated targets.
    let hops = graph.bfs_one_hop("auth-policy", None);
    let mut seen = std::collections::HashSet::new();
    for (edge, _) in &hops {
        assert!(
            seen.insert(edge.target.clone()),
            "bfs_one_hop must not return duplicate targets; duplicate: {}",
            edge.target
        );
    }
}
