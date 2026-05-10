//! Fragmented JSON shard I/O and manifest management.
//!
//! Layout under `.code-cli/index/`:
//! - `manifest.json`        — tracks mtime + size per source file
//! - `code/<blake3>.json`   — per-.rs file: nodes + outbound edges
//! - `policy/<blake3>.json` — per-.md file: policy node + outbound edges

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::types::{CodeNode, Edge, IndexError, PolicyNode};

// ── Manifest ──────────────────────────────────────────────────

/// Per-file entry in the manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    /// FNV-1a 64-bit hash of the relative path (used as shard filename).
    pub hash: String,
    /// Modification time as Unix seconds.
    pub mtime_unix: u64,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Optional content fingerprint of the first 64 KB of the file. Used by
    /// `scan_and_persist` as a tie-break when `(mtime_unix, size_bytes)` are
    /// unchanged — covers the NTFS rapid-double-save case where two writes
    /// land inside the same mtime tick. `None` for manifests written before
    /// this field existed; behaves like the v1 mtime+size-only invalidation
    /// in that case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
}

/// Top-level manifest tracking all indexed source files.
///
/// `Clone` lets the parallel scan path snapshot the cached state once and
/// hand a `Arc<Manifest>` to each worker future without locking.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Manifest schema version.
    pub version: u32,
    /// Rust source files.
    pub code_files: HashMap<String, FileEntry>,
    /// Policy markdown files.
    pub policy_files: HashMap<String, FileEntry>,
}

/// Per-`.rs`-file shard: code nodes and their outbound edges.
#[derive(Debug, Serialize, Deserialize)]
pub struct CodeShard {
    pub nodes: Vec<CodeNode>,
    pub edges_outbound: Vec<Edge>,
}

/// Per-`.md`-file shard: one policy node and its outbound edges.
#[derive(Debug, Serialize, Deserialize)]
pub struct PolicyShard {
    pub node: PolicyNode,
    pub edges_outbound: Vec<Edge>,
}

// ── Path helpers ──────────────────────────────────────────────

/// Returns the `.code-cli/index/` directory under `root`.
pub fn index_dir(root: &Path) -> PathBuf {
    root.join(".code-cli").join("index")
}

fn manifest_path(root: &Path) -> PathBuf {
    index_dir(root).join("manifest.json")
}

fn code_shard_path(root: &Path, hash: &str) -> PathBuf {
    index_dir(root).join("code").join(format!("{}.json", hash))
}

fn policy_shard_path(root: &Path, hash: &str) -> PathBuf {
    index_dir(root)
        .join("policy")
        .join(format!("{}.json", hash))
}

/// Compute a deterministic hex hash for a relative file path.
///
/// blake3-256 truncated to the first 16 hex chars (64 bits of entropy) — same
/// shard-filename surface as the original FNV-1a 64-bit implementation but
/// with cryptographic collision resistance. blake3 is SIMD-accelerated so
/// the per-call cost stays in the same envelope as FNV-1a for short inputs.
///
/// On the first build after upgrading from FNV-1a, every shard filename
/// rotates: the prior manifest's hash field no longer matches what `path_hash`
/// computes, so `read_code_shard` returns `Ok(None)` and the build falls back
/// to a clean reparse for that file. Subsequent builds use the new shards.
pub fn path_hash(rel_path: &str) -> String {
    let digest = blake3::hash(rel_path.as_bytes());
    let hex = digest.to_hex();
    hex.as_str()[..16].to_string()
}

// ── Manifest I/O ─────────────────────────────────────────────

/// Load the manifest from disk. Returns an empty default if absent.
pub async fn load_manifest(root: &Path) -> Result<Manifest, IndexError> {
    let path = manifest_path(root);
    match tokio::fs::read(&path).await {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(e) => Err(IndexError::Io(e)),
    }
}

/// Atomically write the manifest to disk.
pub async fn save_manifest(root: &Path, manifest: &Manifest) -> Result<(), IndexError> {
    ensure_dirs(root).await?;
    let path = manifest_path(root);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(manifest)?;
    atomic_write(&tmp, &path, &bytes).await
}

// ── Shard I/O ────────────────────────────────────────────────

/// Write a code shard atomically.
pub async fn write_code_shard(
    root: &Path,
    hash: &str,
    shard: &CodeShard,
) -> Result<(), IndexError> {
    ensure_dirs(root).await?;
    let path = code_shard_path(root, hash);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(shard)?;
    atomic_write(&tmp, &path, &bytes).await
}

/// Write a policy shard atomically.
pub async fn write_policy_shard(
    root: &Path,
    hash: &str,
    shard: &PolicyShard,
) -> Result<(), IndexError> {
    ensure_dirs(root).await?;
    let path = policy_shard_path(root, hash);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(shard)?;
    atomic_write(&tmp, &path, &bytes).await
}

/// Read a code shard. Returns `None` if the shard does not exist.
pub async fn read_code_shard(root: &Path, hash: &str) -> Result<Option<CodeShard>, IndexError> {
    let path = code_shard_path(root, hash);
    match tokio::fs::read(&path).await {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(IndexError::Io(e)),
    }
}

/// Read a policy shard. Returns `None` if the shard does not exist.
pub async fn read_policy_shard(root: &Path, hash: &str) -> Result<Option<PolicyShard>, IndexError> {
    let path = policy_shard_path(root, hash);
    match tokio::fs::read(&path).await {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(IndexError::Io(e)),
    }
}

// ── mtime / size helpers ──────────────────────────────────────

/// Read the mtime (Unix seconds) and size in bytes of a file.
///
/// Returns `None` on any I/O error (file vanished between crawl and stat).
pub fn file_mtime_size(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((mtime, meta.len()))
}

/// Async variant of [`file_mtime_size`] backed by `tokio::fs::metadata` so
/// the build pipeline never blocks a tokio worker on a file-stat syscall.
pub async fn file_mtime_size_async(path: &Path) -> Option<(u64, u64)> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((mtime, meta.len()))
}

/// Tie-break content fingerprint for the NTFS rapid-double-save case.
///
/// Reads up to the first 64 KB of `path` and returns an FNV-1a 64-bit hex
/// digest. Cheap (no extra crate dep, single linear scan) and good enough to
/// distinguish two writes that share an mtime tick. Returns `None` on read
/// failure so the caller can fall back to the unconditional reparse path.
pub fn file_content_hash_prefix(path: &Path) -> Option<String> {
    use std::io::Read;
    const PREFIX_BYTES: usize = 64 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; PREFIX_BYTES];
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return None,
        }
    }
    Some(prefix_hex(&buf[..filled]))
}

/// Async variant of [`file_content_hash_prefix`] backed by `tokio::fs` so
/// the build pipeline never blocks a tokio worker on a 64 KB read against
/// slow disks (NFS, network drives, EFS).
pub async fn file_content_hash_prefix_async(path: &Path) -> Option<String> {
    use tokio::io::AsyncReadExt;
    const PREFIX_BYTES: usize = 64 * 1024;
    let mut file = tokio::fs::File::open(path).await.ok()?;
    let mut buf = vec![0u8; PREFIX_BYTES];
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]).await {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(_) => return None,
        }
    }
    Some(prefix_hex(&buf[..filled]))
}

/// blake3-256 of the prefix, truncated to 16 hex chars to keep the manifest
/// `content_hash` field width-stable across the FNV-1a → blake3 migration.
/// The truncation collapses 64 bits of entropy out of 256, which is still
/// vastly more than the rapid-double-save tie-break needs.
fn prefix_hex(bytes: &[u8]) -> String {
    let digest = blake3::hash(bytes);
    let hex = digest.to_hex();
    hex.as_str()[..16].to_string()
}

// ── Private helpers ───────────────────────────────────────────

async fn ensure_dirs(root: &Path) -> Result<(), IndexError> {
    let base = index_dir(root);
    tokio::fs::create_dir_all(base.join("code")).await?;
    tokio::fs::create_dir_all(base.join("policy")).await?;
    Ok(())
}

async fn atomic_write(tmp: &Path, dest: &Path, bytes: &[u8]) -> Result<(), IndexError> {
    let mut file = tokio::fs::File::create(tmp).await?;
    file.write_all(bytes).await?;
    file.flush().await?;
    drop(file);
    rename_with_retry(tmp, dest).await
}

/// `tokio::fs::rename` with bounded retry/backoff for Windows.
///
/// On Windows, antivirus scanners (Defender, V3) and IDE indexers (VS Code,
/// JetBrains) routinely hold short-lived handles on freshly created files.
/// A single rename attempt observes the lock as `OS error 32` ("file in use
/// by another process") and propagates it as `IndexError::Io`, which would
/// otherwise abort the build for what is a recoverable transient. Three
/// attempts at 100 ms / 200 ms / 400 ms delays clear the vast majority of
/// these without surfacing the error. Linux/macOS callers see the same code
/// path but the first attempt almost always succeeds, so the retry budget
/// just bounds worst-case latency to ~700 ms.
async fn rename_with_retry(tmp: &Path, dest: &Path) -> Result<(), IndexError> {
    const ATTEMPTS: u32 = 3;
    let mut delay_ms: u64 = 100;
    let mut last_err: Option<std::io::Error> = None;
    for attempt in 0..ATTEMPTS {
        match tokio::fs::rename(tmp, dest).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                if attempt + 1 == ATTEMPTS {
                    last_err = Some(e);
                    break;
                }
                tracing::debug!(
                    "rename({} → {}) attempt {}/{} failed: {}; retrying in {} ms",
                    tmp.display(),
                    dest.display(),
                    attempt + 1,
                    ATTEMPTS,
                    e,
                    delay_ms
                );
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                delay_ms = delay_ms.saturating_mul(2);
            }
        }
    }
    Err(IndexError::Io(last_err.unwrap_or_else(|| {
        std::io::Error::other("rename retries exhausted without error capture")
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn path_hash_deterministic() {
        let h1 = path_hash("src/lib.rs");
        let h2 = path_hash("src/lib.rs");
        assert_eq!(h1, h2);
        assert_ne!(path_hash("src/lib.rs"), path_hash("src/main.rs"));
        assert_eq!(h1.len(), 16);
    }

    #[tokio::test]
    async fn manifest_round_trip() {
        let dir = TempDir::new().unwrap();
        let mut manifest = Manifest {
            version: 1,
            ..Default::default()
        };
        manifest.code_files.insert(
            "src/lib.rs".to_string(),
            FileEntry {
                hash: "abc".to_string(),
                mtime_unix: 1000,
                size_bytes: 200,
                content_hash: None,
            },
        );
        save_manifest(dir.path(), &manifest).await.unwrap();
        let loaded = load_manifest(dir.path()).await.unwrap();
        assert_eq!(loaded.version, 1);
        assert!(loaded.code_files.contains_key("src/lib.rs"));
    }

    #[tokio::test]
    async fn code_shard_round_trip_includes_edges() {
        use crate::types::{CodeKind, CodeNode, Edge, Relation, Visibility};

        let dir = TempDir::new().unwrap();
        let mut node = CodeNode {
            id: "src::lib::login".to_string(),
            name: "login".to_string(),
            parent_module: "src::lib".to_string(),
            kind: CodeKind::Fn,
            path: "src/lib.rs".to_string(),
            line: 10,
            signature: "pub fn login()".to_string(),
            visibility: Visibility::Public,
            tags: vec![],
            edges: vec![
                Edge {
                    source: "src::lib::login".to_string(),
                    target: "std::io".to_string(),
                    relation: Relation::ImportsFrom,
                },
                Edge {
                    source: "src::lib::login".to_string(),
                    target: "std::fs".to_string(),
                    relation: Relation::ImportsFrom,
                },
                Edge {
                    source: "src::lib::login".to_string(),
                    target: "std::fmt".to_string(),
                    relation: Relation::ImportsFrom,
                },
                Edge {
                    source: "src::lib::login".to_string(),
                    target: "AuthService".to_string(),
                    relation: Relation::ImplementsTrait,
                },
            ],
        };
        let edges_outbound = node.edges.clone();
        let shard = CodeShard {
            nodes: vec![node.clone()],
            edges_outbound: edges_outbound.clone(),
        };

        write_code_shard(dir.path(), "testhash01", &shard)
            .await
            .unwrap();
        let loaded = read_code_shard(dir.path(), "testhash01")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(loaded.nodes.len(), 1);
        node = loaded.nodes.into_iter().next().unwrap();
        assert_eq!(node.edges.len(), 4);
        let imports: Vec<_> = node
            .edges
            .iter()
            .filter(|e| e.relation == Relation::ImportsFrom)
            .collect();
        assert_eq!(imports.len(), 3);
        let impls: Vec<_> = node
            .edges
            .iter()
            .filter(|e| e.relation == Relation::ImplementsTrait)
            .collect();
        assert_eq!(impls.len(), 1);
        assert_eq!(impls[0].target, "AuthService");

        assert_eq!(loaded.edges_outbound.len(), 4);
    }

    /// Regression: `Relation::Calls` (added for v2 LSP-backed call graph)
    /// must serialise as snake-case `"calls"` and survive a shard round-trip
    /// without losing the variant. The variant is reserved before any
    /// populator lands so existing on-disk shards stay forward-compatible.
    #[tokio::test]
    async fn code_shard_round_trips_calls_relation() {
        use crate::types::{CodeKind, CodeNode, Edge, Relation, Visibility};

        let dir = TempDir::new().unwrap();
        let node = CodeNode {
            id: "src::lib::caller".to_string(),
            name: "caller".to_string(),
            parent_module: "src::lib".to_string(),
            kind: CodeKind::Fn,
            path: "src/lib.rs".to_string(),
            line: 1,
            signature: "fn caller()".to_string(),
            visibility: Visibility::Public,
            tags: vec![],
            edges: vec![Edge {
                source: "src::lib::caller".to_string(),
                target: "src::lib::callee".to_string(),
                relation: Relation::Calls,
            }],
        };
        let shard = CodeShard {
            nodes: vec![node.clone()],
            edges_outbound: node.edges.clone(),
        };

        // On-disk JSON must use the snake_case form `"calls"`.
        let serialized = serde_json::to_string(&shard).expect("serialize");
        assert!(
            serialized.contains("\"calls\""),
            "expected snake_case \"calls\" in serialized shard; got: {serialized}"
        );

        write_code_shard(dir.path(), "callshash01", &shard)
            .await
            .unwrap();
        let loaded = read_code_shard(dir.path(), "callshash01")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loaded.nodes.len(), 1);
        let edges = &loaded.nodes[0].edges;
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].relation, Relation::Calls);
        assert_eq!(edges[0].target, "src::lib::callee");
    }

    #[tokio::test]
    async fn policy_shard_round_trip_includes_edges() {
        use crate::types::{DocKind, Edge, PolicyNode, Relation};

        let dir = TempDir::new().unwrap();
        let node = PolicyNode {
            id: "auth-policy".to_string(),
            kind: DocKind::PolicyDoc,
            path: ".code-cli/wiki/auth-policy.md".to_string(),
            tags: vec!["auth".to_string()],
            priority: "high".to_string(),
            summary: Some("Auth policy".to_string()),
            edges: vec![Edge {
                source: "auth-policy".to_string(),
                target: "fn_login".to_string(),
                relation: Relation::ImplementsSpecIn,
            }],
        };
        let edges_outbound = node.edges.clone();
        let shard = PolicyShard {
            node: node.clone(),
            edges_outbound: edges_outbound.clone(),
        };

        write_policy_shard(dir.path(), "policyhash01", &shard)
            .await
            .unwrap();
        let loaded = read_policy_shard(dir.path(), "policyhash01")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(loaded.node.edges.len(), 1);
        assert_eq!(loaded.node.edges[0].target, "fn_login");
        assert_eq!(loaded.node.edges[0].relation, Relation::ImplementsSpecIn);
        assert_eq!(loaded.edges_outbound.len(), 1);
    }
}
