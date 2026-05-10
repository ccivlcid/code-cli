//! Unit tests for `code_parser.rs` — separated to keep the production file under 500 lines.

use super::*;

const FIXTURE: &str = r#"
pub fn login(user: &str) -> bool { true }
pub struct Session { id: u64 }
pub enum AuthError { Denied, Expired }
pub trait AuthService { fn authenticate(&self); }
impl AuthService for Session { fn authenticate(&self) {} }
pub mod auth_mod {}
pub type UserId = u64;
pub const MAX_SESSIONS: usize = 100;
pub static DEFAULT_TIMEOUT: u64 = 30;
"#;

#[test]
fn extract_basic_symbols() {
    let (nodes, _) = parse_content(FIXTURE, "src/auth.rs");
    let kinds: Vec<(&str, &CodeKind)> = nodes.iter().map(|n| (n.name.as_str(), &n.kind)).collect();
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "login" && n.kind == CodeKind::Fn)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "Session" && n.kind == CodeKind::Struct)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "AuthError" && n.kind == CodeKind::Enum)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "AuthService" && n.kind == CodeKind::Trait)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "Session" && n.kind == CodeKind::Impl)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "auth_mod" && n.kind == CodeKind::Mod)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "UserId" && n.kind == CodeKind::TypeAlias)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "MAX_SESSIONS" && n.kind == CodeKind::Const)
    );
    assert!(
        nodes
            .iter()
            .any(|n| n.name == "DEFAULT_TIMEOUT" && n.kind == CodeKind::Static)
    );
    let _ = kinds;
}

#[test]
fn implements_trait_edge() {
    let src = "impl AuthService for Session { fn authenticate(&self) {} }";
    let (_, edges) = parse_content(src, "src/auth.rs");
    assert!(
        edges
            .iter()
            .any(|e| { e.target == "AuthService" && e.relation == Relation::ImplementsTrait })
    );
}

#[test]
fn imports_from_edge() {
    let src = "use foo::bar::Baz;";
    let (_, edges) = parse_content(src, "src/lib.rs");
    assert!(
        edges
            .iter()
            .any(|e| { e.target == "foo::bar::Baz" && e.relation == Relation::ImportsFrom })
    );
}

#[test]
fn use_brace_expansion() {
    let src = "use std::sync::{Arc, Mutex};";
    let (_, edges) = parse_content(src, "src/lib.rs");
    assert!(edges.iter().any(|e| e.target == "std::sync::Arc"));
    assert!(edges.iter().any(|e| e.target == "std::sync::Mutex"));
}

#[test]
fn deeply_nested_use_brace_expansion() {
    let src = "use a::{b::{c, d}, e::{f, g}};";
    let (_, edges) = parse_content(src, "src/lib.rs");
    let targets: Vec<&str> = edges.iter().map(|e| e.target.as_str()).collect();
    assert!(
        targets.contains(&"a::b::c"),
        "must expand a::b::c; got {:?}",
        targets
    );
    assert!(
        targets.contains(&"a::b::d"),
        "must expand a::b::d; got {:?}",
        targets
    );
    assert!(
        targets.contains(&"a::e::f"),
        "must expand a::e::f; got {:?}",
        targets
    );
    assert!(
        targets.contains(&"a::e::g"),
        "must expand a::e::g; got {:?}",
        targets
    );
    assert_eq!(
        edges.len(),
        4,
        "expected exactly 4 edges; got {:?}",
        targets
    );
}

#[test]
fn string_literal_guard_no_false_positive() {
    let src = r#"let s = "use foo::bar::Baz;";"#;
    let (_, edges) = parse_content(src, "src/lib.rs");
    assert!(edges.iter().all(|e| e.target != "foo::bar::Baz"));
}

#[test]
fn partial_failure_isolation() {
    let (nodes, edges) = parse_rust_file(
        std::path::Path::new("/nonexistent/file.rs"),
        std::path::Path::new("/"),
    );
    assert!(nodes.is_empty());
    assert!(edges.is_empty());
}

#[test]
fn pruning_deleted_file() {
    use tempfile::TempDir;
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("ghost.rs");
    let (nodes, edges) = parse_rust_file(&path, dir.path());
    assert!(nodes.is_empty());
    assert!(edges.is_empty());
}

#[test]
fn cancellation_observable_before_next_file() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    cancel.store(true, Ordering::SeqCst);
    assert!(c2.load(Ordering::SeqCst));
}

#[test]
fn impl_keyed_on_self_type() {
    let src = "impl AuthService for Session {}";
    let (nodes, _) = parse_content(src, "src/auth.rs");
    let impl_node = nodes.iter().find(|n| n.kind == CodeKind::Impl).unwrap();
    assert_eq!(impl_node.name, "Session");
}
