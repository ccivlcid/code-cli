//! Core data types for the RAG graph index.
//!
//! All public enums are `#[non_exhaustive]` so future variants can be added
//! without breaking downstream match arms.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Opaque node identifier (crate-path + name, e.g. `crates::code_cli_core::engine::Engine`).
pub type NodeId = String;

/// Visibility of a code symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Visibility {
    /// `pub` — visible everywhere.
    Public,
    /// `pub(crate)` — visible within the crate.
    PubCrate,
    /// `pub(super)` — visible in parent module.
    PubSuper,
    /// Private (default).
    Private,
}

/// High-level node kind discriminant split into code and doc species.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// A code symbol node.
    Code(CodeKind),
    /// A documentation/policy node.
    Doc(DocKind),
}

/// Fine-grained Rust symbol kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum CodeKind {
    /// `fn` item.
    Fn,
    /// `struct` item.
    Struct,
    /// `enum` item.
    Enum,
    /// `trait` item.
    Trait,
    /// `impl` block (keyed on self-type name).
    Impl,
    /// `mod` item.
    Mod,
    /// `type` alias.
    TypeAlias,
    /// `const` item.
    Const,
    /// `static` item.
    Static,
}

/// Fine-grained documentation / policy node kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    /// General policy document.
    PolicyDoc,
    /// Architectural pattern description.
    PatternDoc,
    /// Reference to a code location.
    CodeReference,
    /// Template code snippet.
    TemplateCode,
    /// Concrete implementation example.
    ExampleImpl,
    /// Developer guide.
    Guide,
}

/// A code-symbol node extracted from a `.rs` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeNode {
    /// Fully-qualified node identifier.
    pub id: NodeId,
    /// Short identifier name (used in `name_index`).
    pub name: String,
    /// Module path containing this symbol (e.g. `crates::code_cli_core::engine`).
    pub parent_module: String,
    /// Symbol kind.
    pub kind: CodeKind,
    /// Source file path relative to workspace root.
    pub path: String,
    /// 1-based line number of the definition.
    pub line: usize,
    /// Signature text (first line of the definition).
    pub signature: String,
    /// Visibility modifier.
    pub visibility: Visibility,
    /// Tags — empty in v1; reserved for v1.5 tag-inference.
    pub tags: Vec<String>,
    /// Outbound edges from this symbol.
    pub edges: Vec<Edge>,
}

/// A policy/wiki document node extracted from a `.md` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyNode {
    /// Node identifier (file stem, e.g. `auth-policy`).
    pub id: NodeId,
    /// Document kind.
    pub kind: DocKind,
    /// Source file path relative to workspace root.
    pub path: String,
    /// Tags from frontmatter.
    pub tags: Vec<String>,
    /// Priority from frontmatter (`high`, `medium`, `low`).
    pub priority: String,
    /// One-line summary from frontmatter `summary:` field.
    pub summary: Option<String>,
    /// Outbound edges (from `related:` frontmatter field).
    pub edges: Vec<Edge>,
}

/// An edge between two nodes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Edge {
    /// Source node identifier.
    pub source: NodeId,
    /// Target node identifier.
    pub target: NodeId,
    /// Relationship type.
    pub relation: Relation,
}

/// Relationship kinds.
///
/// `#[non_exhaustive]` keeps the enum open for future variants without
/// breaking existing match arms.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// A type implements a trait (`impl Trait for Type`).
    ImplementsTrait,
    /// A module imports a path (`use foo::bar::Baz`).
    ImportsFrom,
    /// A type or module uses another type.
    UsesType,
    /// A policy governs a code module.
    Governs,
    /// One node depends on another.
    DependsOn,
    /// A policy specifies the behaviour implemented by a code node.
    ImplementsSpecIn,
    /// One type/doc extends another.
    Extends,
    /// One node calls another (caller → callee). Populated post-build by an
    /// optional reference provider (LSP `textDocument/references` in v2).
    /// Not produced by the regex parsers in v1; the variant is reserved here so
    /// the BFS / serialization path is wired up before the populator lands.
    Calls,
}

/// Errors produced by the index subsystem.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum IndexError {
    /// Underlying I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialisation / deserialisation failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// The workspace root path is invalid or inaccessible.
    #[error("invalid workspace root: {0}")]
    InvalidRoot(String),

    /// The index build was cancelled.
    #[error("index build cancelled")]
    Cancelled,

    /// The workspace changed between snapshot and completion.
    #[error("workspace changed during query, retry")]
    WorkspaceChanged,
}
