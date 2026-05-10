//! `GraphHandle` — lazy-loading, generation-tracked wrapper around `Graph`.
//!
//! Concurrency properties:
//! - `OnceCell` coalesces concurrent first-build calls (no double-scan).
//! - `generation: AtomicU64` + `root: RwLock<PathBuf>` allow cwd-change
//!   detection across async boundaries.
//! - `cancel: AtomicBool` lets the engine request cooperative cancellation
//!   between file iterations.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tokio::sync::{OnceCell, RwLock};

use crate::graph::Graph;
use crate::types::IndexError;
use crate::view::write_view_file;

#[cfg(test)]
use std::path::Path;

#[path = "handle_build.rs"]
mod handle_build;

/// Lazy, generation-tracked handle to the unified graph.
///
/// Cheap to construct (`new` performs no I/O). The first call to `ensure()`
/// triggers the actual workspace scan and shard writes.
///
/// `cell` is wrapped in an `Arc<OnceCell<...>>` inside an `RwLock` so a cwd
/// change can atomically swap in a *fresh* `OnceCell` without invalidating
/// the OnceCell's coalescing behaviour for the new generation. Direct
/// `OnceCell` cannot be reset, which previously meant that
/// `bump_generation_and_set_root` left a stale graph cached forever.
pub struct GraphHandle {
    cell: RwLock<Arc<OnceCell<Arc<Graph>>>>,
    /// Monotonically increasing generation counter. Incremented on cwd change.
    generation: AtomicU64,
    /// Current workspace root (guarded for concurrent cwd-change detection).
    root: RwLock<PathBuf>,
    /// Cooperative cancellation flag.
    cancel: AtomicBool,
}

impl std::fmt::Debug for GraphHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphHandle")
            .field("generation", &self.generation.load(Ordering::Relaxed))
            .finish()
    }
}

impl GraphHandle {
    /// Construct a new handle rooted at `root`. No I/O is performed.
    pub fn new(root: PathBuf) -> Self {
        Self {
            cell: RwLock::new(Arc::new(OnceCell::new())),
            generation: AtomicU64::new(0),
            root: RwLock::new(root),
            cancel: AtomicBool::new(false),
        }
    }

    /// Snapshot the current `(generation, root)` pair.
    ///
    /// Callers should capture this before calling `ensure()` and compare
    /// afterwards to detect concurrent cwd changes.
    pub async fn snapshot(&self) -> (u64, PathBuf) {
        let generation = self.generation.load(Ordering::Acquire);
        let root = self.root.read().await.clone();
        (generation, root)
    }

    /// Ensure the graph is built, waiting for the scan to complete if needed.
    ///
    /// Concurrent callers coalesce on the inner `OnceCell`. After a
    /// `bump_generation_and_set_root`, the cell is replaced by a fresh one,
    /// so callers that arrive after the bump start a new build for the new
    /// workspace.
    pub async fn ensure(&self) -> Result<Arc<Graph>, IndexError> {
        let cell = {
            let guard = self.cell.read().await;
            Arc::clone(&guard)
        };
        cell.get_or_try_init(|| self.build()).await.map(Arc::clone)
    }

    /// Non-blocking read of the graph if it is already built for the current
    /// generation. Returns `None` if the background build has not completed
    /// or if the cell was just reset by a cwd change.
    pub fn try_get_ready(&self) -> Option<Arc<Graph>> {
        let guard = self.cell.try_read().ok()?;
        guard.get().map(Arc::clone)
    }

    /// Invalidate the current graph and update the workspace root.
    ///
    /// Atomically: signals cancellation to any in-flight build, swaps the
    /// workspace root, increments the generation counter, and replaces the
    /// `OnceCell` with a fresh one so the next `ensure()` triggers a real
    /// scan against the new root (rather than returning the previous root's
    /// stale graph).
    pub async fn bump_generation_and_set_root(&self, new_root: PathBuf) {
        self.cancel.store(true, Ordering::Release);
        // Take both write locks together so observers either see the old or
        // fully-rotated state.
        let mut root_guard = self.root.write().await;
        let mut cell_guard = self.cell.write().await;
        *root_guard = new_root;
        *cell_guard = Arc::new(OnceCell::new());
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.cancel.store(false, Ordering::Release);
    }

    /// Build (if needed), then enrich the graph in place with `Relation::Calls`
    /// edges from `provider`.
    ///
    /// Pattern mirrors [`force_rebuild`]: the graph is cloned, mutated, and
    /// the resulting `Arc<Graph>` is installed into a fresh `OnceCell` so
    /// concurrent readers atomically pick up the enriched state. Returns the
    /// number of `Calls` edges inserted (pre-dedupe; on-graph dedupe happens
    /// inside `attach_code_edge`).
    ///
    /// Bails out with `Ok(0)` if the workspace root changed during the
    /// (potentially slow) provider round-trip — the partial enrichment for
    /// the previous root is discarded rather than installed against a stale
    /// generation.
    pub async fn enrich_with_calls(
        self: &Arc<Self>,
        provider: Arc<dyn crate::lsp_calls::ReferenceProvider>,
    ) -> Result<usize, IndexError> {
        let gen_before = self.generation.load(Ordering::Acquire);
        let root = self.root.read().await.clone();

        let base = self.ensure().await?;
        let mut working = (*base).clone();
        let added = crate::lsp_calls::enrich_calls(&mut working, provider.as_ref(), &root).await;

        let gen_after = self.generation.load(Ordering::Acquire);
        if gen_after != gen_before {
            tracing::info!(
                "Discarding LSP-calls enrichment: workspace generation changed (was {gen_before}, now {gen_after})"
            );
            return Ok(0);
        }

        let arc_graph = Arc::new(working);
        let new_cell = OnceCell::new();
        let _ = new_cell.set(arc_graph);
        *self.cell.write().await = Arc::new(new_cell);
        Ok(added)
    }

    /// Force a full rescan regardless of whether the cell is already populated.
    ///
    /// Replaces the `OnceCell` with one pre-populated with the new graph, so
    /// `try_get_ready` and `ensure` immediately observe the fresh state.
    /// Returns the count of code symbols indexed.
    pub async fn force_rebuild(self: &Arc<Self>) -> Result<usize, IndexError> {
        let root = self.root.read().await.clone();
        let graph = self.scan_and_persist(&root).await?;
        let count = graph.all_code_nodes().count();
        write_view_file(&graph, &root).await?;
        let arc_graph = Arc::new(graph);
        let new_cell = OnceCell::new();
        // `set` only fails if already initialised; OnceCell is brand new so
        // this cannot happen, but ignore the error defensively rather than
        // unwrap.
        let _ = new_cell.set(Arc::clone(&arc_graph));
        *self.cell.write().await = Arc::new(new_cell);
        Ok(count)
    }

    /// Kick a background build without blocking the caller.
    ///
    /// Safe to call multiple times — `OnceCell` ensures at most one scan runs.
    /// No-ops gracefully when called outside a tokio runtime (e.g. in sync tests).
    pub fn kick_background_build(self: &Arc<Self>) {
        if tokio::runtime::Handle::try_current().is_err() {
            // No runtime available (e.g. sync unit tests) — skip background build.
            return;
        }
        let handle = Arc::clone(self);
        tokio::spawn(async move {
            if let Err(e) = handle.ensure().await {
                tracing::warn!("Background graph build failed: {}", e);
            }
        });
    }

    // Build / scan logic lives in `handle_build.rs` so this file stays
    // under the project's 500-line file budget.
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[tokio::test]
    async fn ensure_builds_graph() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("lib.rs"), "pub fn hello() {}").unwrap();

        let handle = GraphHandle::new(root.to_path_buf());
        let graph = handle.ensure().await.unwrap();
        assert!(!graph.is_empty());
    }

    #[tokio::test]
    async fn snapshot_generation_increments() {
        let dir = TempDir::new().unwrap();
        let handle = GraphHandle::new(dir.path().to_path_buf());
        let (gen0, _) = handle.snapshot().await;
        handle
            .bump_generation_and_set_root(dir.path().to_path_buf())
            .await;
        let (gen1, _) = handle.snapshot().await;
        assert!(gen1 > gen0);
    }

    #[tokio::test]
    async fn cwd_mismatch_detectable() {
        let dir = TempDir::new().unwrap();
        let dir2 = TempDir::new().unwrap();
        let handle = GraphHandle::new(dir.path().to_path_buf());
        let (gen_before, root_before) = handle.snapshot().await;
        handle
            .bump_generation_and_set_root(dir2.path().to_path_buf())
            .await;
        let (gen_after, _) = handle.snapshot().await;
        // Generation changed → caller can detect mismatch.
        assert_ne!(gen_before, gen_after);
        assert_eq!(root_before, dir.path());
    }

    /// Regression: previously the `OnceCell` could not be reset, so after a
    /// cwd change `ensure()` kept returning the **old** workspace's graph.
    /// This test pins down that behaviour by populating dir1 with one symbol,
    /// scanning, then swapping to dir2 (with a different symbol) and asserting
    /// that the new ensure() reflects dir2's content, not dir1's.
    #[tokio::test]
    async fn ensure_returns_fresh_graph_after_cwd_change() {
        let dir1 = TempDir::new().unwrap();
        let dir2 = TempDir::new().unwrap();
        let src1 = dir1.path().join("src");
        let src2 = dir2.path().join("src");
        fs::create_dir_all(&src1).unwrap();
        fs::create_dir_all(&src2).unwrap();
        fs::write(src1.join("lib.rs"), "pub fn alpha_only_in_dir1() {}").unwrap();
        fs::write(src2.join("lib.rs"), "pub fn beta_only_in_dir2() {}").unwrap();

        let handle = GraphHandle::new(dir1.path().to_path_buf());
        let g1 = handle.ensure().await.unwrap();
        assert!(
            g1.all_code_nodes().any(|n| n.name == "alpha_only_in_dir1"),
            "first ensure must see dir1 symbols"
        );
        assert!(
            !g1.all_code_nodes().any(|n| n.name == "beta_only_in_dir2"),
            "first ensure must not see dir2 symbols"
        );

        handle
            .bump_generation_and_set_root(dir2.path().to_path_buf())
            .await;

        let g2 = handle.ensure().await.unwrap();
        assert!(
            g2.all_code_nodes().any(|n| n.name == "beta_only_in_dir2"),
            "post-bump ensure must see dir2 symbols (regression: OnceCell reset)"
        );
        assert!(
            !g2.all_code_nodes().any(|n| n.name == "alpha_only_in_dir1"),
            "post-bump ensure must NOT serve the stale dir1 graph"
        );
    }

    /// Regression: `force_rebuild` previously built a fresh graph but did not
    /// install it into the cell, leaving `try_get_ready` returning the stale
    /// pre-rebuild snapshot.
    #[tokio::test]
    async fn force_rebuild_installs_fresh_graph_in_cache() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("lib.rs"), "pub fn first() {}").unwrap();

        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let _ = handle.ensure().await.unwrap();
        assert!(
            handle
                .try_get_ready()
                .unwrap()
                .all_code_nodes()
                .any(|n| n.name == "first")
        );

        // Add a second symbol on disk and force a rescan.
        fs::write(src.join("lib.rs"), "pub fn first() {}\npub fn second() {}").unwrap();
        let count = handle.force_rebuild().await.unwrap();
        assert!(count >= 2);

        let after = handle.try_get_ready().unwrap();
        assert!(
            after.all_code_nodes().any(|n| n.name == "second"),
            "force_rebuild must install the fresh graph; try_get_ready must not return the stale one"
        );
    }

    /// PR C: NTFS rapid-double-save tie-break.
    ///
    /// Within a single mtime tick, an edit that does not change byte length
    /// must still be detected by the index — otherwise the cached shard for
    /// the previous content keeps getting served. The tie-break is the first
    /// 64 KB content fingerprint added to `FileEntry`; this test simulates
    /// the worst-case timing by calling `force_rebuild` twice with mtime
    /// frozen via `filetime` is overkill, so we instead exercise the
    /// invalidation path directly: parse once, mutate the file in-place to
    /// the same byte count, force-rebuild, assert the new symbol is in the
    /// graph. (Real systems may also see an mtime bump, but this asserts
    /// the index does not *rely* on that.)
    #[tokio::test]
    async fn force_rebuild_picks_up_same_size_content_change() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(&src).unwrap();
        // 22 chars exactly.
        fs::write(src.join("lib.rs"), "pub fn alpha_one() {}\n").unwrap();

        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        let _ = handle.ensure().await.unwrap();
        assert!(
            handle
                .try_get_ready()
                .unwrap()
                .all_code_nodes()
                .any(|n| n.name == "alpha_one")
        );

        // Replace with the same byte count but different identifier. If the
        // index only invalidated by (mtime, size) and the OS happened to keep
        // the same mtime tick, this would be missed. The content_hash field
        // forces a reparse.
        fs::write(src.join("lib.rs"), "pub fn beta_two() {}\n\n").unwrap();
        let _ = handle.force_rebuild().await.unwrap();

        let after = handle.try_get_ready().unwrap();
        assert!(
            after.all_code_nodes().any(|n| n.name == "beta_two"),
            "force_rebuild must pick up the new symbol after a same-size edit"
        );
        assert!(
            !after.all_code_nodes().any(|n| n.name == "alpha_one"),
            "stale symbol from the previous content must not survive"
        );
    }

    /// `enrich_with_calls` must (1) build the graph if needed, (2) attach the
    /// provider's references as `Relation::Calls` edges, and (3) install the
    /// enriched graph so `try_get_ready` returns it without a re-scan.
    #[tokio::test]
    async fn enrich_with_calls_installs_enriched_graph() {
        use crate::lsp_calls::{RefLocation, ReferenceProvider};
        use crate::types::Relation;
        use async_trait::async_trait;
        use std::sync::Mutex;

        struct StaticProvider {
            // (file, def_line) → references
            map: Mutex<std::collections::HashMap<(std::path::PathBuf, u32), Vec<RefLocation>>>,
        }

        #[async_trait]
        impl ReferenceProvider for StaticProvider {
            async fn references(&self, file: &Path, line: u32, _col: u32) -> Vec<RefLocation> {
                self.map
                    .lock()
                    .unwrap()
                    .get(&(file.to_path_buf(), line))
                    .cloned()
                    .unwrap_or_default()
            }
        }

        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("lib.rs"),
            "pub fn callee() {}\npub fn caller() {}\n",
        )
        .unwrap();

        let handle = Arc::new(GraphHandle::new(dir.path().to_path_buf()));
        // First build creates the symbols.
        let _ = handle.ensure().await.unwrap();

        // Pretend `callee` (defined at line 1) is referenced inside `caller`
        // (defined at line 2). The provider speaks absolute paths.
        let map = std::collections::HashMap::from([(
            (dir.path().join("src/lib.rs"), 1u32),
            vec![RefLocation {
                file: dir.path().join("src/lib.rs"),
                line: 2,
                col: 0,
            }],
        )]);
        let provider: Arc<dyn ReferenceProvider> = Arc::new(StaticProvider {
            map: Mutex::new(map),
        });

        let added = handle.enrich_with_calls(provider).await.unwrap();
        assert!(added >= 1, "expected at least one Calls edge attempt");

        let enriched = handle
            .try_get_ready()
            .expect("enrich_with_calls must install the graph atomically");
        let caller = enriched
            .all_code_nodes()
            .find(|n| n.name == "caller")
            .expect("caller node present");
        assert!(
            caller
                .edges
                .iter()
                .any(|e| e.relation == Relation::Calls && e.target.ends_with("callee")),
            "caller must have Calls edge to callee after enrichment; got {:?}",
            caller.edges
        );
    }

    #[tokio::test]
    async fn ensure_preserves_parsed_edges_for_traversal() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("lib.rs"),
            "pub trait AuthService {}\nimpl AuthService for Session {}\n",
        )
        .unwrap();

        let handle = GraphHandle::new(dir.path().to_path_buf());
        let graph = handle.ensure().await.unwrap();
        let results = graph.find(
            "Session",
            &[crate::types::NodeKind::Code(crate::types::CodeKind::Impl)],
            20,
        );
        let node_id = match results.as_slice() {
            [crate::graph::FindResult::Code(node)] => node.id.clone(),
            other => panic!("expected one impl node, got {other:?}"),
        };

        let hops = graph.bfs_one_hop(&node_id, None);

        assert!(
            hops.iter().any(|(_, target)| {
                matches!(target, crate::graph::NodeRef::Code(node) if node.name == "AuthService")
            }),
            "parsed impl edge must survive GraphHandle build"
        );
    }
}
