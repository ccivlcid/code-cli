//! code-cli RAG Graph index — unified graph of code symbols and policy/wiki nodes.
//!
//! See `docs/RAG_GRAPH.md` for the design vision and `.omc/plans/rag-graph-v1-full.md`
//! for the consensus-approved implementation plan. This crate hosts the v1 hybrid
//! `Graph` (code nodes + policy nodes + edges) consumed by both `code-cli-core` (engine
//! ownership, `[Graph Context]` auto-injection in M3) and `code-cli-tools` (the
//! `GraphQuery` model-callable tool).
//!
//! # Memory budget
//! - ~80 .rs files (this repo) → ~2.4 MB resident
//! - ~1 k files → ~30 MB
//! - ~10 k files → ~300 MB; degrades gracefully with a `tracing::warn!` at 5 k files
//!
//! # Storage
//! - Hot path (per-file): `.code-cli/index/code/<blake3>.json`,
//!   `.code-cli/index/policy/<blake3>.json`, `.code-cli/index/manifest.json`.
//!   Shard filenames are a 16-hex blake3-256 prefix of the relative path
//!   (`storage::path_hash`).
//! - Cold path (read-only view, gen1-shape): `.code-cli/index/graph.json` regenerated
//!   on every full reindex.
//!
//! # Parser
//! tree-sitter CSTs for Rust / TypeScript / Python / Go / Java / XML+MyBatis;
//! regex parser retained for JSP (no published tree-sitter grammar) and for
//! Rust `use`-statement edge expansion (`use_parser::extract_use_paths` —
//! still tested as the canonical brace-expansion implementation).

pub mod code_parser;
pub mod crawl;
pub mod go_parser;
pub mod graph;
pub mod handle;
pub mod java_parser;
pub mod jsp_parser;
pub mod lsp_calls;
pub mod path;
pub mod policy_parser;
pub mod python_parser;
pub mod storage;
pub mod ts_parser;
pub mod types;
pub mod use_parser;
pub mod view;
pub mod xml_parser;

// Public re-exports for the most commonly used types.
pub use graph::{Graph, NodeRef};
pub use handle::GraphHandle;
pub use types::{
    CodeKind, CodeNode, DocKind, Edge, IndexError, NodeId, NodeKind, PolicyNode, Relation,
    Visibility,
};
