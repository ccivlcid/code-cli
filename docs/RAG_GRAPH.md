# RAG Graph

This document describes code-cli's code-side retrieval system: a graph index that lets the model locate code with one tool call instead of guessing through `Glob` + `Grep`. **Status: v2 shipped.** v1 (M1 symbol index, M2 cross-kind edges, M3 auto-injection) is gated by the `CODE_CLI_GRAPH_INJECTION` env-var (default: ON). v2 layers an LSP-backed `Relation::Calls` populator and a reverse edge index that answers "who calls / imports / implements X?" via `direction: 'inbound'`, gated by the `CODE_CLI_GRAPH_LSP_CALLS` env-var (default: ON).

The full v1 implementation plan is at `.omc/plans/rag-graph-v1-full.md` (ralplan consensus iter 2 APPROVE). The Day-0 parser spike is at `.omc/plans/rag-graph-v1-full-spike.md` (regex chosen for both symbols and edges; no tree-sitter deps).

## Why this exists

A typical "where is X" question today goes through this loop:

```text
user prompt
  -> model issues Glob "**/*.rs"  (broad guess)
  -> model issues Grep "X"        (textual mention, not definition)
  -> model Reads 10–30 files trying to find the right one
  -> ~30 K input tokens spent before any real work
```

RAG Graph replaces the first three steps with one tool call:

```text
user prompt
  -> model issues GraphQuery { query: "X", edge_traversal: 1 }
  -> returns [{ node: {file, line, kind, signature, parent_module}, edges_out: [...] }]
  -> model Reads exactly the file the index pointed at
  -> ~3 K input tokens for the same answer
```

The driver is **accuracy + token efficiency**: every blind file Read is a token cost the user pays. RAG Graph turns code lookup from a probabilistic search into a deterministic index lookup.

## Relationship to the wiki system

RAG Graph absorbs both code symbols and policy nodes (frontmatter from `.code-cli/wiki/*.md`). The legacy `WikiGraph` struct has been deleted. The unified `Graph` (in the `code-cli-index` crate) holds both **code nodes** (auto-extracted from source) AND **policy nodes** (frontmatter-parsed from `.code-cli/wiki/`). When the graph is ready, `engine.rs::build_prompt_with_context` emits `[Graph Context]`. Cold turns (graph still building) emit nothing — zero filesystem I/O.

| System | Source | Authored by | Answers | Status |
|---|---|---|---|---|
| **RAG Graph** | source code + `.code-cli/wiki/*.md` | automatic parser + frontmatter (+ LSP-backed call graph in v2) | "Where is this defined / who calls it / which policy governs it" | **v2 shipped** |

## Four-layer vision

```text
                                    ┌─ Layer 4: Auto-routing            ✅ v1 (M3)
                                    │   model doesn't have to call a tool —
                                    │   relevant nodes auto-injected per turn
                                    │
            ┌───────────────────────┼─ Layer 3: Semantic embeddings     ⏳ v4
            │                       │   function-level vectors, "this query
            │                       │   means roughly that function"
            │                       │
            │           ┌───────────┼─ Layer 2: Call graph              ✅ v2
            │           │           │   imports_from + implements_trait (M2)
            │           │           │   + LSP-backed `calls` (v2)
            │           │           │   + reverse edge index (`direction: inbound`)
            │           │           │
┌───────────┼───────────┼───────────┼─ Layer 1: Symbol index            ✅ v1 (M1)
│           │           │           │   functions, types, traits, modules
│           │           │           │   keyed by name + prefix
│  regex (chosen)       │           │
│           │  LSP find_references  │
│           │           │  fastembed / API
│           │           │           │  prompt-budget aware injection
```

| Layer | Capability | v1 status |
|---|---|---|
| 1 — Symbol Index | "where is `X` defined" by name | ✅ shipped (M1) — Rust, TS/JS, Python, Go, Java, JSP |
| 2 — Call Graph | "what does `X` call / import / implement" + reverse "who calls / imports / implements `X`" | ✅ shipped — `imports_from` + `implements_trait` in M2, LSP-populated `calls` + `Direction::Inbound`/`Outbound`/`Both` BFS in v2 |
| 4 — Auto-routing | `[Graph Context]` injected per turn | ✅ shipped (M3, kill-switch protected) |
| 3 — Embeddings | natural-language code search | ⏳ v4 (optional) |

## v1 = M1 + M2 + M3 (shipped)

### M1 — Symbol index + `GraphQuery` tool

- New workspace crate `crates/code-cli-index/` with concrete `Node`, `NodeKind` (`Code(CodeKind)` / `Doc(DocKind)`, `#[non_exhaustive]`), `Edge`, `Relation` (`#[non_exhaustive]`, `Calls` excluded for v1), `GraphHandle`. Both `code-cli-core` and `code-cli-tools` depend on it.
- New tool `GraphQuery { query, kinds?, limit?, edge_traversal? }` registered in `code-cli-tools`. Read-only, concurrency-safe, auto-allowed in `Default` and `AcceptEdits` modes.
- Lazy `tokio::sync::OnceCell` build: `Engine::new_inner` constructs `Arc<GraphHandle>` cheaply (no I/O), `tokio::spawn` kicks the actual scan. Concurrent first-uses coalesce; cwd change cancels in-flight via `bump_generation_and_set_root`. Setter `attach_graph` is defined at `engine.rs:223` and parallels the agent-runtime `runtime.set_hooks` injection pattern (allowing the shared `Arc<GraphHandle>` to be wired in after construction).
- Storage: fragmented per-file shards at `.code-cli/index/code/<fnv1a64>.json` and `.code-cli/index/policy/<fnv1a64>.json` plus `.code-cli/index/manifest.json`. The shard filename is a 16-hex FNV-1a 64-bit hash of the relative path (`storage::path_hash`); `blake3` is a v2 candidate but is **not** a v1 dependency. mtime+size invalidation. NTFS rapid-double-save accepted risk; `/reindex` slash command is the manual mitigation.
- Day-0 spike Round 2: regex parser chosen — symbol recall 98.8 % / FPR 2.1 %; edge recall 90.4 % / FPR 0.2 %. `tree-sitter` is **not** a v1 dep.
- Language coverage: Rust (`code_parser.rs`), TypeScript/JavaScript (`ts_parser.rs`), Python (`python_parser.rs`), Go (`go_parser.rs`), Java (`java_parser.rs`), and JSP (`jsp_parser.rs`). Per-language dispatch lives in `code_parser::parse_source_file`. Recall numbers above are Rust-corpus measurements; other languages share the regex approach with per-language extractor regressions in their own `mod tests`.

### M2 — Cross-kind edges + traversal

- `imports_from` (from `use foo::{bar, baz}` after balanced-brace expansion to handle 3+ levels of nesting — fixes the `code-cli-server/src/lib.rs` corner case the spike flagged) and `implements_trait` (from `impl Trait for Type`, keyed on the self type per spike followup #4).
- Policy → code edges from frontmatter `related: [...]` field, auto-converted to `Relation::ImplementsSpecIn`.
- `GraphQueryTool` accepts `edge_traversal: u8` (default 0; pass `1` for one-hop traversal — the field is hop depth, not a boolean). When ≥ 1, BFS one hop from each matched node and returns `[{ node, edges_out: [{relation, target_id, target_node}] }]` with dedupe by `node_id`. Flat mode (`edge_traversal = 0`) returns `{ nodes, edges: [] }` instead.
- `Graph::bfs_one_hop(node_id, relation_filter)` is the underlying primitive.
- `/reindex` slash command (manual escape hatch).
- Storage shards now round-trip the full `Edge` set per node.

### M3 — Auto-injection

- `engine.rs::build_prompt_with_context` has two branches:
  1. **Kill-switch off** (`CODE_CLI_GRAPH_INJECTION=off`) → no context injection.
  2. **Graph ready** → `Graph::format_for_prompt` → `[Graph Context]` with adaptive 8000-char budget and **2000-char code-node floor** when both kinds match. Cold turn (graph still building): emit nothing — **zero per-turn filesystem I/O**. Asserted by `test_graph_not_ready_skips_injection`.
- `CODE_CLI_GRAPH_INJECTION` env var read once at `Engine::new_inner` and cached. Flipping to `off` requires a process restart.
- gen1-shape view file at `.code-cli/index/graph.json` regenerated on every full reindex via atomic tmp+rename. Shape: `{ version, description, nodes: [{dir, file, tags}], tables: [] }`.

## v2 = LSP-backed call graph + reverse-direction lookup (shipped)

v2 layers on top of v1 without changing any v1 surface. Five small PRs:

### v2.PR1 — `Relation::Calls` variant + on-disk format

- Adds `Relation::Calls` to `code-cli-index/src/types.rs`. The enum is `#[non_exhaustive]` so the addition is ABI-safe for downstream match arms.
- JSON shards round-trip the variant as snake-case `"calls"` (regression test in `storage.rs::tests::code_shard_round_trips_calls_relation`).
- `Graph::bfs_one_hop` already handles unknown relations via the optional filter, so the new variant flows through traversal without per-call-site changes (regression test in `graph_tests.rs::bfs_one_hop_traverses_calls_relation`).

### v2.PR2 — `lsp_calls` module: trait + enrichment algorithm

- New module `crates/code-cli-index/src/lsp_calls.rs` defines:
  - `RefLocation { file, line, col }` — normalized 1-based reference site.
  - `ReferenceProvider` async trait — `references(file, line, col) -> Vec<RefLocation>`.
  - `enrich_calls(graph, provider, root) -> usize` — iterates every `CodeKind::Fn` node, asks the provider for references, resolves each reference's *enclosing* function, and pushes `(caller_id → callee_id, Relation::Calls)` edges.
- Caller resolution heuristic: pick the `Fn` node in the same file with the largest definition line `≤ ref_line`. Documented as "wrong-but-bounded, never out-of-file" — nested fn parents may attribute to the outer function.
- Two-phase algorithm to avoid holding a graph borrow across `.await`: gather `(caller, callee)` pairs first, then `graph.insert_code_edges(...)` once for atomic dedupe via `push_unique_edge`.
- `MockReferenceProvider` lives in the module's `mod tests` for unit tests; not re-exported.

### v2.PR3 — `LspReferenceProvider` adapter + engine wire-up

- `crates/code-cli-tools/src/lsp_references.rs` implements `ReferenceProvider` on top of `LspManager`. Converts 1-based input to 0-based LSP positions, calls `textDocument/references`, normalises the result back to 1-based `RefLocation`s. No-server-for-extension is a soft skip (returns empty), not an error.
- `LspManager::get_or_start_for_extension` exposed publicly (was `get_server` private) so callers outside the module can lazy-start servers.
- `GraphHandle::enrich_with_calls`: `force_rebuild` pattern — clones the existing graph, runs `enrich_calls` on the copy, atomically swaps the cell. `Graph` derives `Clone` so this is cheap relative to the parser pass. Aborts and discards the enriched copy if the workspace generation changes mid-flight.
- `src/main.rs` spawns a background `enrich_with_calls` immediately after `GraphHandle` construction. `LspManager::clone()` lets the registry keep the original. Failure is logged at warn-level — the graph still serves M1+M2 edges if LSP enrichment fails.
- Kill-switch: `CODE_CLI_GRAPH_LSP_CALLS=off` skips the spawn entirely. Lazy LSP boot — the language server is not started until the first reference query inside `enrich_calls`, so projects with no LSP config pay zero cost.

### v2.PR4 — `GraphQueryTool` description + tool example surface

- Tool description and `crates/code-cli-core/prompts/system.md` now mention the `calls` relation explicitly.
- New example query: "What does `run_turn_loop` call into?" → `query='run_turn_loop', edge_traversal=1, direction='outbound'`.
- Regression test (`graph_query.rs::tests::traversal_output_includes_calls_edge`) verifies that an enriched graph surfaces a `Calls` edge through the tool's JSON output.

### v2.PR5 — Reverse-direction lookup (`direction: inbound`)

- New field on `Graph`: `incoming_edges: HashMap<NodeId, Vec<Edge>>`. `attach_code_edge` now records the reverse edge after the outbound push, deduplicated via the same `push_unique_edge` helper. File-level edges (where `edge.source` is a path rather than a node id) still record by `target`, but `bfs_one_hop_directed` skips them on the inbound side because their source does not resolve to a node — matches parser intent for `imports_from`.
- New `Direction` enum (`Outbound` / `Inbound` / `Both`) and `Graph::bfs_one_hop_directed(node_id, direction, relation_filter)`. v1's `bfs_one_hop` is now a thin wrapper around `bfs_one_hop_directed(., Outbound, .)` — every existing caller (cross_kind_fixture, graph_tests, build_traversal_output) is unchanged.
- `GraphQueryTool` accepts an optional `direction` parameter (`'outbound'` (default) / `'inbound'` / `'both'`). The traversal output adds a `direction` label so the model can disambiguate; `target_id` and `target_node` always describe the *neighbour* end of the edge, regardless of direction.
- `NodeRef::id` is now public so the tool layer can serialise the neighbour id cleanly.
- Two regression tests pin the contract: `graph_tests.rs::bfs_one_hop_directed_inbound_returns_caller` covers the BFS primitive, and `graph_query.rs::tests::inbound_direction_surfaces_caller` is end-to-end through enrichment + JSON.

### v2 ADR

**Decision** — keep `code-cli-index` LSP-free; define `ReferenceProvider` as a trait there and let `code-cli-tools` supply the production impl. Reverse direction lives as a second `bfs_one_hop_directed` mode driven by an `incoming_edges` HashMap kept in sync from `attach_code_edge`. Both call-graph enrichment and reverse lookup ride the existing v1 invariants (`OnceCell` + generation counter + kill-switch).

**Drivers** — preserve the `code-cli-provider ← code-cli-tools ← code-cli-core ← code-cli-tui` dependency direction (LSP must stay in `code-cli-tools`); avoid changing v1 caller signatures; keep v2 a one-env-var rollback like v1.

**Alternatives considered**

- **In-band call extraction in the regex parser** — rejected. Heuristic accuracy on call-site detection is materially worse than `textDocument/references`. Parser stays at symbol+import level; LSP earns the `Calls` edges.
- **Mutating `Arc<Graph>` in place via `Mutex`** — rejected. The OnceCell pattern around `Arc<Graph>` is read-mostly and lock-free for queries; a Mutex would serialise every lookup. Cloning the graph for enrichment costs ~N×CodeNode but happens at most once per workspace boot or `/reindex`, vs. once per query.
- **Direction as a string at the `Graph` API** — rejected. Closed-set enum gives compile-time checks for the BFS code; the string surface lives only at the JSON tool boundary where input is untrusted anyway.
- **Reverse index that stores `(neighbour_id, edge_index)` instead of a copied `Edge`** — rejected for v2. Copy is cheap relative to parser pass; index-by-position would couple the reverse table to the outbound vector's mutation order, fragile under future edits.

**Why chosen** — trait-in-`code-cli-index` keeps the dep arrow clean; `force_rebuild`-style atomic install keeps queries lock-free; `Direction::Outbound` as the BFS default keeps every v1 caller working without churn.

**Consequences** — `Graph` is now `Clone`; reverse index roughly doubles in-memory edge bytes (still inside the v1 300 MB budget at 10 k files); LSP boot cost is amortised because `enrich_with_calls` only opens each file once per server lifetime.

**Out of scope (deferred)** — multi-language `Calls` (v2 is Rust-only via rust-analyzer); incremental enrichment on individual file save (v2 enriches once per workspace boot or `/reindex`); cross-file caller fan-out beyond a single hop (v2 stops at one BFS hop, like v1).

## ADR (v1)

**Decision** — ship `GraphQuery` tool plus a new `code-cli-index` workspace crate. Lazy build via `GraphHandle` (`tokio::sync::OnceCell` + generation counter + root tracking). Fragmented JSON storage. mtime+size invalidation. Regex parser (Day-0 spike Round 2 cleared both gates). Auto-inject `[Graph Context]` into system prompt with kill-switch.

**Drivers** — AI file-finding accuracy and token efficiency; dep-direction compliance (`code-cli-provider ← code-cli-tools ← code-cli-core ← code-cli-tui`); zero cost on non-Rust sessions; zero per-turn filesystem I/O during the cold-turn fallback window.

**Alternatives considered**

- **Trait shim in `code-cli-tools`, impl in `code-cli-core`** — rejected. The cited cross-crate precedent (`LspManager`) was shown by review to live entirely inside `code-cli-tools` and never cross a crate boundary; the trait approach would freeze the API surface and force `dyn` boxing on the hot path.
- **Engine-only auto-injection mirroring `WikiGraph`** — rejected for v1 root architecture (the model-callable advantage matters), but absorbed as M3's auto-injection layer on top of M1+M2.
- **tree-sitter parser** — rejected. Day-0 Round 1 verdict was a measurement artifact (`tree-sitter::QueryCursor::matches()` 0.22 duplicate-visit bug). Round 2 with DFS walk showed regex matches tree-sitter coverage within the gates; tree-sitter would have added 1–2 MB to the binary for no measured benefit.

**Why chosen** — concrete types eliminate trait ossification and `dyn` indirection; lazy + setter avoids waste on non-Rust sessions; generation counter handles cwd-reentrancy; regex parser keeps the binary small; kill-switch makes M3 rollback a one-env-var flip.

**Consequences** — one new workspace crate; first `GraphQuery` call has ~200–800 ms latency (warmup); `/reindex` exposed for manual rebuild; `[Graph Context]` header used when graph is ready; cold turns emit nothing (no wiki fallback); new pattern owned explicitly with no in-repo precedent for cross-crate handle sharing.

**Out of scope (deferred at v1)** — Layer 3 embedding semantic search (v4); content-hash invalidation tie-break; multi-process file lock; fuzzy match. Layer 2 LSP-backed `Calls` edges *were* deferred at v1 and **shipped in v2**.

## Known limitations (v1 + v2)

- **NTFS rapid double-save**: within a 10 ms tick, mtime+size may miss a change. Mitigation: `/reindex`. Still-open candidate: content-hash tie-break.
- **No fuzzy match**: design preserves room via a future `GraphQueryOptions` struct without breaking the v1 surface.
- **Memory at 10 k files** ≈ 300 MB for v1; v2's reverse index roughly doubles edge bytes (≈+30 MB at 10 k files). Degrades gracefully (warn-log at 5 k files); does not OOM. Future: LRU or streaming.
- **Regex parser precision**: Rust, TypeScript/JavaScript, Python, Go, Java, and JSP extractors are shipped, but they are regex-based symbol/import extractors rather than AST-perfect parsers.
- **`Calls` edges are Rust-only** (rust-analyzer). v2 ships `Relation::Calls` populated from LSP `find_references` for Rust; multi-language call graphs are deferred.
- **Caller resolution is heuristic** — see `lsp_calls::resolve_caller`. References inside a nested `fn` whose parent is also indexed may attribute to the outer function. Wrong-but-bounded: never out-of-file.
- **No multi-process write protection** — shard writes are last-writer-wins per file. Future may add a file lock.
- **Cold-turn first-launch UX**: a fresh process indexing a 1k-file repo injects no context for the first ~1–2 turns until the background graph build finishes, then switches to `[Graph Context]`. No wiki fallback (WikiGraph deleted).
- **LSP enrichment latency**: rust-analyzer must boot before `enrich_calls` can populate `Calls` edges. The first `direction: 'inbound'` query against a fresh process may return only `imports_from` / `implements_trait` neighbours until enrichment lands; subsequent queries see the full call graph.

## Roadmap

| Milestone | Scope | Status | Driver to start |
|---|---|---|---|
| M1 — Symbol index | `GraphQuery` tool, name + prefix queries | ✅ shipped | user request |
| M2 — Cross-kind edges | `imports_from`, `implements_trait`, policy `related:`, BFS traversal | ✅ shipped | depends on M1 |
| M3 — Auto-injection | `[Graph Context]` per turn, kill-switch | ✅ shipped | depends on M2 |
| v1.5 — `WikiGraph` removal | Drop `engine.wiki` field, delete `wiki.rs`, remove cold-turn fallback | ✅ done | — |
| v2 — Call graph | `Relation::Calls` populated via LSP `find_references` + reverse edge index + `direction: outbound\|inbound\|both` on `GraphQuery` | ✅ shipped | impact-analysis ("who calls X?") |
| v2.1 — Multi-language `Calls` | Bind `lsp_calls` to TS/Python/Go/Java LSP servers in addition to rust-analyzer | ⏳ next | non-Rust users want call graphs |
| v3 — Multi-language | TS/JS, Python, Go, Java, JSP extractors plugged into the same `Node`/`Edge` shape | 🟡 partial (extractors shipped in v1; AST-grade precision deferred) | non-Rust users adopt code-cli |
| v4 — Embeddings | `SemanticSearch(query)` for natural-language code search | ⏳ optional | natural-language code search demand |

## Related

- `.omc/plans/rag-graph-v1-full.md` — full v1 plan (ralplan iteration 2, APPROVE)
- `.omc/plans/rag-graph-v1-full-spike.md` — Day-0 parser spike (regex chosen, Round 2)
- `.omc/plans/rag-graph-v1-symbol-find.md` — earlier symbol-only plan, superseded
- `crates/code-cli-index/` — the index crate
  - `src/lsp_calls.rs` — v2 `ReferenceProvider` trait + `enrich_calls` post-build enrichment
  - `src/handle.rs` — v2 `GraphHandle::enrich_with_calls` atomic install path
  - `src/graph.rs` — v2 reverse `incoming_edges` index + `Direction` enum + `bfs_one_hop_directed`
- `crates/code-cli-tools/src/graph_query.rs` — the model-callable tool (v2 `direction` parameter, `target_id`/`target_node` neighbour semantics)
- `crates/code-cli-tools/src/lsp_references.rs` — v2 production `ReferenceProvider` over `LspManager`
- `crates/code-cli-core/src/engine.rs` — `pub graph: Arc<GraphHandle>` field, `attach_graph` setter, `build_prompt_with_context` 2-branch injection
- `src/main.rs::spawn_lsp_calls_enrichment` — the v2 background enrichment kick-off + `CODE_CLI_GRAPH_LSP_CALLS` kill-switch
- `crates/code-cli-core/prompts/system.md` — model-side guidance, including the v2 `direction: 'inbound'` recipe for caller discovery
- `docs/devwiki_graph_education_guide.md` — original 3-layer DevWiki concept (Korean)
- `.claude/skills/graph-context-harness.md` — the OMC skill that originally framed this approach
