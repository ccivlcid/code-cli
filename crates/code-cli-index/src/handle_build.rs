//! Build pipeline for [`super::GraphHandle`].
//!
//! Lives in its own file so `handle.rs` stays under the 500-line file budget.
//! Split out of `handle.rs` after `scan_and_persist` outgrew the 40-line
//! function budget — each scan stage now has its own helper.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use futures::StreamExt;

use crate::code_parser::parse_source_file;
use crate::crawl::{CrawledFile, collect_files};
use crate::graph::Graph;
use crate::policy_parser::parse_policy_file;
use crate::storage::{
    CodeShard, FileEntry, Manifest, PolicyShard, file_content_hash_prefix_async,
    file_mtime_size_async, load_manifest, path_hash, read_code_shard, save_manifest,
    write_code_shard, write_policy_shard,
};
use crate::types::{CodeNode, Edge, IndexError};
use crate::view::write_view_file;

use super::GraphHandle;

const LARGE_WORKSPACE_WARN_FILES: usize = 5_000;
/// Concurrent file-parse fan-out cap.
///
/// Bounded to keep `spawn_blocking` worker pressure predictable and to give
/// disk caching a chance to amortise across siblings. 8 is the empirical
/// sweet spot — saturates 4-6 cores worth of regex work without thrashing
/// the blocking-thread pool when several `GraphHandle` instances run in
/// parallel (dashboard + TUI both holding one).
const FILE_PARSE_CONCURRENCY: usize = 8;

/// Per-code-file cache decision computed from manifest + filesystem state.
enum CodeAction {
    /// File is new or has changed; reparse and persist a fresh shard.
    Reparse {
        mtime: u64,
        size: u64,
        /// Pre-computed content fingerprint, when the rapid-double-save
        /// tie-break already produced one. Saves a redundant 64 KB read in
        /// the common path.
        content_hash: Option<String>,
    },
    /// Cached shard is still valid; load it instead of reparsing.
    LoadCached,
}

/// Per-file output produced by the parallel code-file scan, fed into a
/// sequential merge step that owns the mutable `Manifest` and `Graph`.
enum FileBuildResult {
    /// Shard was rebuilt — caller should refresh both manifest entry and
    /// graph nodes/edges.
    Reparsed {
        rel_path: String,
        hash: String,
        mtime: u64,
        size: u64,
        content_hash: Option<String>,
        nodes: Vec<CodeNode>,
        edges: Vec<Edge>,
    },
    /// Cached shard was reused — caller should add nodes/edges only;
    /// manifest entry already valid.
    Loaded {
        nodes: Vec<CodeNode>,
        edges: Vec<Edge>,
    },
    /// Cache read failed in a non-fatal way (logged at warn). Drop silently
    /// rather than crashing the whole index build.
    Skipped,
}

/// Per-policy-file cache decision. Policy markdown is unlikely to land two
/// edits inside one mtime tick, so we don't track a content fingerprint here.
enum PolicyAction {
    Reparse { mtime: u64, size: u64 },
    LoadCached,
}

impl GraphHandle {
    pub(super) async fn build(&self) -> Result<Arc<Graph>, IndexError> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(IndexError::Cancelled);
        }
        let root = self.root.read().await.clone();
        let graph = self.scan_and_persist(&root).await?;
        if let Err(e) = write_view_file(&graph, &root).await {
            tracing::warn!("Failed to write view file: {}", e);
        }
        Ok(Arc::new(graph))
    }

    pub(super) async fn scan_and_persist(&self, root: &Path) -> Result<Graph, IndexError> {
        if !root.exists() {
            return Err(IndexError::InvalidRoot(root.display().to_string()));
        }

        let mut manifest = load_manifest(root).await?;
        let (source_files, policy_files) = collect_files(root);
        let mut graph = Graph::new();

        if source_files.len() > LARGE_WORKSPACE_WARN_FILES {
            tracing::warn!(
                "Large workspace: {} source files. Index may use >300 MB RAM.",
                source_files.len()
            );
        }

        let code_edges = self
            .process_code_files(root, &source_files, &mut manifest, &mut graph)
            .await?;
        graph.insert_code_edges(code_edges);

        self.process_policy_files(root, &policy_files, &mut manifest, &mut graph)
            .await?;

        manifest.version = 1;
        if let Err(e) = save_manifest(root, &manifest).await {
            tracing::warn!("Failed to save manifest: {}", e);
        }

        Ok(graph)
    }

    async fn process_code_files(
        &self,
        root: &Path,
        source_files: &[CrawledFile],
        manifest: &mut Manifest,
        graph: &mut Graph,
    ) -> Result<Vec<Edge>, IndexError> {
        // Snapshot the manifest so each parallel worker reads a consistent
        // view of the cache state. The merge step at the end of this
        // function owns the only mutable manifest reference, so cache hits
        // and misses cannot race.
        let snapshot = Arc::new(manifest.clone());
        let root_buf = root.to_path_buf();
        let owned_files: Vec<CrawledFile> = source_files.to_vec();

        let mut stream = futures::stream::iter(owned_files)
            .map(|crawled| {
                let snapshot = Arc::clone(&snapshot);
                let root_buf = root_buf.clone();
                async move { process_one_code_file(crawled, root_buf, snapshot).await }
            })
            .buffer_unordered(FILE_PARSE_CONCURRENCY);

        let mut code_edges = Vec::new();
        while let Some(result) = stream.next().await {
            // Polling cancel between completed results is enough — the
            // already-spawned futures will finish on their own (tokio
            // cannot abort an arbitrary future cooperatively), and the
            // worst-case bounded by FILE_PARSE_CONCURRENCY remaining files.
            if self.cancel.load(Ordering::Acquire) {
                return Err(IndexError::Cancelled);
            }
            apply_code_file_result(result, manifest, graph, &mut code_edges);
        }
        Ok(code_edges)
    }

    async fn process_policy_files(
        &self,
        root: &Path,
        policy_files: &[CrawledFile],
        manifest: &mut Manifest,
        graph: &mut Graph,
    ) -> Result<(), IndexError> {
        for crawled in policy_files {
            if self.cancel.load(Ordering::Acquire) {
                return Err(IndexError::Cancelled);
            }
            let hash = path_hash(&crawled.rel_path);
            match decide_policy_action(crawled, manifest).await {
                PolicyAction::Reparse { mtime, size } => {
                    reparse_and_persist_policy(root, crawled, &hash, mtime, size, manifest, graph)
                        .await;
                }
                PolicyAction::LoadCached => {
                    load_or_reparse_policy(root, crawled, &hash, graph).await;
                }
            }
        }
        Ok(())
    }
}

/// Drive one code file through the cache-decision + parse + persist pipeline.
///
/// Runs entirely on owned data so it can live inside `buffer_unordered`.
/// CPU-bound parsing is offloaded to `spawn_blocking` so the regex sweep
/// never blocks a tokio worker thread, and cache reads/writes are async.
async fn process_one_code_file(
    crawled: CrawledFile,
    root: PathBuf,
    manifest: Arc<Manifest>,
) -> FileBuildResult {
    let hash = path_hash(&crawled.rel_path);
    match decide_code_action(&crawled, &manifest).await {
        CodeAction::Reparse {
            mtime,
            size,
            content_hash,
        } => {
            let (nodes, edges) = spawn_blocking_parse(crawled.abs_path.clone(), root.clone()).await;
            let shard = CodeShard {
                nodes: nodes.clone(),
                edges_outbound: edges.clone(),
            };
            if let Err(e) = write_code_shard(&root, &hash, &shard).await {
                tracing::warn!("Failed to write code shard {}: {}", hash, e);
            }
            let final_content_hash = match content_hash {
                Some(h) => Some(h),
                None => file_content_hash_prefix_async(&crawled.abs_path).await,
            };
            FileBuildResult::Reparsed {
                rel_path: crawled.rel_path,
                hash,
                mtime,
                size,
                content_hash: final_content_hash,
                nodes,
                edges,
            }
        }
        CodeAction::LoadCached => match read_code_shard(&root, &hash).await {
            Ok(Some(shard)) => FileBuildResult::Loaded {
                nodes: shard.nodes,
                edges: shard.edges_outbound,
            },
            Ok(None) => {
                // Shard file missing despite manifest entry — reparse without
                // refreshing the manifest so the next build retries the write.
                let (nodes, edges) =
                    spawn_blocking_parse(crawled.abs_path.clone(), root.clone()).await;
                FileBuildResult::Loaded { nodes, edges }
            }
            Err(e) => {
                tracing::warn!("Failed to read code shard {}: {}", hash, e);
                FileBuildResult::Skipped
            }
        },
    }
}

/// Run the regex parser on a tokio blocking thread so the per-file CPU
/// burst (8-language regex set, plus impl/use scans) does not stall the
/// async runtime worker thread doing the I/O fan-out.
async fn spawn_blocking_parse(abs: PathBuf, root: PathBuf) -> (Vec<CodeNode>, Vec<Edge>) {
    tokio::task::spawn_blocking(move || parse_source_file(&abs, &root))
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("Parse blocking task failed: {}", e);
            (Vec::new(), Vec::new())
        })
}

/// Sequential merge of one parallel-scan result into the live build state.
fn apply_code_file_result(
    result: FileBuildResult,
    manifest: &mut Manifest,
    graph: &mut Graph,
    code_edges: &mut Vec<Edge>,
) {
    match result {
        FileBuildResult::Reparsed {
            rel_path,
            hash,
            mtime,
            size,
            content_hash,
            nodes,
            edges,
        } => {
            manifest.code_files.insert(
                rel_path,
                FileEntry {
                    hash,
                    mtime_unix: mtime,
                    size_bytes: size,
                    content_hash,
                },
            );
            for node in nodes {
                graph.insert_code_node(node);
            }
            code_edges.extend(edges);
        }
        FileBuildResult::Loaded { nodes, edges } => {
            for node in nodes {
                graph.insert_code_node(node);
            }
            code_edges.extend(edges);
        }
        FileBuildResult::Skipped => {}
    }
}

async fn decide_code_action(crawled: &CrawledFile, manifest: &Manifest) -> CodeAction {
    let (mtime, size) = file_mtime_size_async(&crawled.abs_path)
        .await
        .unwrap_or((0, 0));
    let cached = manifest.code_files.get(&crawled.rel_path);
    let mtime_size_match = cached
        .map(|entry| entry.mtime_unix == mtime && entry.size_bytes == size)
        .unwrap_or(false);

    // Compute the content fingerprint *only* if mtime+size match the cached
    // entry — otherwise we already know we'll reparse and the hash read would
    // be wasted I/O. This keeps the steady-state (no edits) cost identical to
    // v1 and only pays the prefix-read cost when a rapid-save tie-break could
    // matter.
    let new_content_hash = if mtime_size_match {
        match cached.and_then(|entry| entry.content_hash.as_ref()) {
            Some(cached_hash) => match file_content_hash_prefix_async(&crawled.abs_path).await {
                Some(fresh) if &fresh == cached_hash => None,
                Some(fresh) => Some(fresh),
                None => None,
            },
            None => None,
        }
    } else {
        file_content_hash_prefix_async(&crawled.abs_path).await
    };

    if !mtime_size_match || new_content_hash.is_some() {
        CodeAction::Reparse {
            mtime,
            size,
            content_hash: new_content_hash,
        }
    } else {
        CodeAction::LoadCached
    }
}

async fn decide_policy_action(crawled: &CrawledFile, manifest: &Manifest) -> PolicyAction {
    let (mtime, size) = file_mtime_size_async(&crawled.abs_path)
        .await
        .unwrap_or((0, 0));
    let needs_reparse = manifest
        .policy_files
        .get(&crawled.rel_path)
        .map(|entry| entry.mtime_unix != mtime || entry.size_bytes != size)
        .unwrap_or(true);
    if needs_reparse {
        PolicyAction::Reparse { mtime, size }
    } else {
        PolicyAction::LoadCached
    }
}

async fn reparse_and_persist_policy(
    root: &Path,
    crawled: &CrawledFile,
    hash: &str,
    mtime: u64,
    size: u64,
    manifest: &mut Manifest,
    graph: &mut Graph,
) {
    let Some(node) = parse_policy_file(&crawled.abs_path, root) else {
        return;
    };
    let edges = node.edges.clone();
    let shard = PolicyShard {
        node: node.clone(),
        edges_outbound: edges,
    };
    if let Err(e) = write_policy_shard(root, hash, &shard).await {
        tracing::warn!("Failed to write policy shard {}: {}", hash, e);
    }
    manifest.policy_files.insert(
        crawled.rel_path.clone(),
        FileEntry {
            hash: hash.to_string(),
            mtime_unix: mtime,
            size_bytes: size,
            // Policy markdown files are unlikely to land two edits inside an
            // mtime tick the way source files can during a rebuild — leave the
            // tie-break hash unset so the v1 mtime+size invalidation rule
            // still drives reparses on first observation.
            content_hash: None,
        },
    );
    graph.insert_policy_node(node);
}

async fn load_or_reparse_policy(root: &Path, crawled: &CrawledFile, hash: &str, graph: &mut Graph) {
    match crate::storage::read_policy_shard(root, hash).await {
        Ok(Some(shard)) => {
            graph.insert_policy_node(shard.node);
        }
        Ok(None) => {
            if let Some(node) = parse_policy_file(&crawled.abs_path, root) {
                graph.insert_policy_node(node);
            }
        }
        Err(e) => {
            tracing::warn!("Failed to read policy shard {}: {}", hash, e);
        }
    }
}
