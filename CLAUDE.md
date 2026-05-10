# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

code-cli is a Rust-native AI coding agent shipped as a single `code-cli` binary. The binary supports three runtime modes that all share the same core engine, tool registry, permission model, and session storage:

- Interactive TUI (default) — `crates/code-cli-tui` (ratatui + crossterm)
- Headless print mode — `--print -p "<prompt>"`
- Local API server — `serve` subcommand, axum-based (`crates/code-cli-server`, default `127.0.0.1:3100`)

The shared-engine design is load-bearing: provider behavior, permission checks, tool execution, hooks, MCP, and session state must stay consistent across entrypoints. When adding a feature, ask which crate owns it before editing.

## Workspace layout and dependency direction

```
Leaves:        code-cli-provider     code-cli-index     code-cli-mcp (independent)
                     ↑              ↑
                     └──────┬───────┘
                            │
                       code-cli-tools  ←  code-cli-core  ←  code-cli-tui, code-cli-server
                                          ↑
                                     code-cli-index also feeds core directly
                                     (engine owns Arc<GraphHandle>)

src/main.rs (code-cli bin) wires all crates together
```

Read: `A ← B` means B depends on A. `code-cli-tools` consumes `code-cli-provider` AND `code-cli-index`. `code-cli-core` consumes `code-cli-tools` AND `code-cli-index`. `code-cli-tui` and `code-cli-server` consume `code-cli-core` (transitively reaching everything below). `code-cli-mcp` is a leaf with no dependents inside the workspace.

| Crate | Responsibility |
|---|---|
| `code-cli-provider` | `LlmProvider` trait. Layout: `api/` (anthropic, openai/) for direct HTTP API providers; `cli/` (claude/, codex/, gemini/, cursor.rs, fallback.rs) for managed CLI providers — each vendor folder owns both its config and its stream-json parser. Plus SSE streaming, rate limiting, OAuth usage polling |
| `code-cli-index` | RAG Graph crate: `Node`, `Edge`, `Relation`, `Graph`, `GraphHandle` (`OnceCell` + generation counter). tree-sitter parsers for Rust / TS-JS / Python / Go / Java / XML+MyBatis (regex retained for JSP and the Rust `use`-statement balanced-brace expander in `use_parser.rs`). Frontmatter parser (canonical source, `code-cli-core::wiki` deleted), fragmented JSON shard storage, gen1-shape view file, BFS traversal, `format_for_prompt` (8000-char budget + 2000-char code floor). Consumed by both `code-cli-core` (engine ownership + auto-injection) and `code-cli-tools` (`GraphQuery` tool). |
| `code-cli-tools` | `Tool` trait, built-in tools (Bash, Read, Write, Edit, Grep, Glob, WebFetch/Search, AskUser, Task*, EnterPlanMode/Worktree, Lsp, **GraphQuery**), permissions, MCP tool bridge, orchestration |
| `code-cli-core` | `Engine` (conversation runtime, owns `pub graph: Arc<GraphHandle>`). `engine.rs` declares submodules under `engine/` (`init`, `submit`, `runtime_context`, `session`, `skills`, `prompt`, `helpers`); each owns part of `impl Engine`. Plus `query` (turn loop), config, sessions, hooks, skills, memory, compaction, cron, swarm, agent_tool, provider_factory, setup wizard |
| `code-cli-tui` | Ratatui app. `app/` submodules (`input`, `messages`, `skills_sync`, `commands`, `turn`, `history`) carve `App` impls by domain. `stream/` submodules split per-`TurnEvent` handler (`text_delta`, `tool_lifecycle`, `turn_complete`, `disconnect`, `file_change`, `format_helpers`). Plus event loop, rendering, slash commands (incl. `/reindex`), command palette, mention picker, MCP UI, session preview, themes |
| `code-cli-server` | REST + SSE + WebSocket endpoints; in-memory session→Engine pool; localhost-only CORS |
| `code-cli-mcp` | MCP JSON-RPC stdio client (one child per server, multiplexed pending requests, lifecycle/cancellation) |

Cycles between these crates are forbidden — the dependency arrows above are enforced manually. Don't make `code-cli-tools` depend on `code-cli-tui`, and don't make `code-cli-provider` reach into `code-cli-tools` or `code-cli-core`.

## Core flow

```
user input
  → Engine::submit() (code-cli-core/src/engine.rs)
  → run_turn_loop (code-cli-core/src/query/*)
  → LlmProvider::stream_completion (code-cli-provider)
  → StreamEvent → TurnEvent forwarding
  → tool calls → permission preflight → Tool::call (code-cli-tools)
  → tool results appended → loop until end-turn / cancel / safety limit
  → TurnEvent stream consumed by TUI / print stdout / SSE / WS
```

The turn loop has explicit safety limits for repeated tool use, repeated errors, cancellation, and context pressure. Compaction trims oversized tool results and summarizes old history; messages added after a compaction snapshot must not be lost.

API providers run code-cli's native tool loop (code-cli owns tools, MCP, permissions, Pre/PostToolUse hooks). CLI providers delegate the inner tool loop to the external CLI — code-cli still owns startup, cwd, skills prompt injection, lifecycle hooks, MCP config, and permission preflight, but the CLI's internal `Read`/`Write`/`Bash` calls do **not** become code-cli-native tool calls and do not pass through code-cli's Pre/PostToolUse hooks.

## Build, test, lint

The required local gate before finishing any non-trivial change:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/quality-check.ps1
```

This runs `cargo fmt --all --check` → `cargo check --workspace` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace` → `cargo build --release`. Use `-SkipRelease` for inner-loop iterations, but a session-ending verification must include the release build.

Individual commands:

```bash
cargo check --workspace
cargo test --workspace
cargo test -p code-cli-core <test_name>     # single crate / single test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo build --release
```

`code-cli install` (the subcommand, not `cargo install`) does `cargo build --release --features tauri` then copies the binary to `~/.cargo/bin`. The `tauri` feature is always on for installed binaries so `/pen-edit` can launch the Tauri pen-shell instead of silently falling back to the OS browser. On Windows it warns if the MSVC linker (`link.exe`) is missing but does not bail — cargo may still find it via vswhere.

## Hard rules (enforced)

The Edit/Write hook at `.claude/hooks/check-code-length.sh` will **block** commits and warn on these:

- **BLOCK**: production `unwrap()`, `expect()`, or `panic!()` outside `#[cfg(test)]` / `#[test]`. Use `?`, `unwrap_or_default()`, or `anyhow::Context::context()` instead.
- **WARN**: functions over 40 lines, files over 500 lines.

Also from `docs/AI_MAINTAINABILITY.md`:

- No `todo!()` or `unimplemented!()` in production code.
- Do not make a >500-line file worse unless it's a deliberate transitional refactor.
- Any fix touching retry, compaction, permissions, hooks, MCP, or path safety **must** add a regression test.
- Prefer extracting helpers over piling more branches into `run_turn_loop`, provider streaming, or TUI render/event functions.
- Preserve unrelated dirty worktree changes; read shared files before editing.

## High-risk areas (extra care + tests)

- `crates/code-cli-core/src/query/*` — turn-loop orchestration, compaction, hook continuation, tool execution.
- `crates/code-cli-tools/src/orchestration.rs` — permission flow and tool context updates.
- `crates/code-cli-mcp/src/lib.rs` and submodules — child process lifecycle, pending JSON-RPC requests, cancellation.
- `crates/code-cli-provider/src/cli/runtime.rs` and `crates/code-cli-provider/src/cli/<vendor>/parser.rs` — delegated CLI protocol parsing, Windows shim arg validation (CVE-2024-24576), and per-vendor stream-json translation.
- `crates/code-cli-tui/src/render/`, `crates/code-cli-tui/src/event/`, `crates/code-cli-tui/src/stream/` — verify CJK width behavior and small-terminal layouts; the streaming stable-prefix cache (`render/streaming.rs`, `app.streaming_stable_len`) needs explicit guards on every byte-slice path.

## Conventions

- Crates use the `code-cli-` prefix; the user-facing binary is `code-cli`.
- Errors: `thiserror` enums in library crates, `anyhow::Result` in app/binary code, `ToolResult::error()` from tool implementations (never panic from a tool).
- Async: `tokio::fs` / `tokio::process` for I/O, `tokio::sync::Mutex/RwLock` (not `std::sync`) when a lock is held across `.await`, `tokio_util::sync::CancellationToken` for cancellation, `mpsc::unbounded_channel` for event streams (`TurnEvent`, crossterm events).
- `///` doc comments on all public APIs.

### Adding a new tool

1. Create `crates/code-cli-tools/src/<name>.rs` and implement `Tool` (name, description, input_schema, call). Override `is_concurrency_safe()` and `is_read_only()` if applicable.
2. `pub mod <name>;` in `crates/code-cli-tools/src/lib.rs`.
3. Register it in `build_tool_registry` in `src/main.rs`.
4. Permissions and hook firing happen in `code-cli-tools/src/orchestration.rs` — verify destructive tools route through them.

### Adding a new provider

For an HTTP API provider:
1. Create `crates/code-cli-provider/src/api/<name>.rs` (or `api/<name>/` directory) implementing `LlmProvider`. Handle SSE parsing (Anthropic event format vs. OpenAI `data: [DONE]`) and tool_use / function-call conversion.
2. `pub mod <name>;` in `crates/code-cli-provider/src/api.rs`.
3. Add the provider name to `code_cli_core::config::KNOWN_PROVIDERS` and wire creation in `code-cli-core/src/provider_factory.rs` (import from `code_cli_provider::api::<name>`).

For a managed CLI provider:
1. Create `crates/code-cli-provider/src/cli/<name>/mod.rs` exposing `pub(super) fn config() -> CliConfig` (and optionally `apply_permission_args` / `context_window` / `max_output_tokens`).
2. If the CLI emits a custom stream-json shape, add `crates/code-cli-provider/src/cli/<name>/parser.rs` and declare `pub(super) mod parser;` in `mod.rs`. Promote the entry function (e.g. `push_<name>_external_tool_event`) to `pub(in crate::cli)` so the dispatcher in `cli/parser.rs` can call it.
3. Add a match arm in `cli/mod.rs` (`cli_config`, optionally `apply_permission_args`/`context_window`/`max_output_tokens`) and in `cli/parser.rs` (`parse_<name>_event`). For `CliProvider::for_provider`, add a constructor in `cli.rs`.
4. Add the provider to `code_cli_core::config::KNOWN_PROVIDERS` and `provider_factory.rs`.

## Config and runtime data

- Global config: `~/.code-cli/config.toml` (provider keys, default model, `[tui]`, `[mcp.<server>]`, `[lsp.<server>]`).
- Sessions: `~/.code-cli/sessions/<id>.json`. `Session::is_valid_id` is enforced before any filesystem access — don't bypass it.
- Project-local config: `.code-cli/project.toml` (system_prompt, disabled_tools, aliases) and `.code-cli/skills/<name>/SKILL.md` (project skills override global skills with the same name).
- Skills, hooks, slash commands, and trigger keywords are unified under skills (frontmatter declares all three). Loading order is deterministic by path.
- The local API server binds to `127.0.0.1` by default. Bearer-token auth is **required** for non-loopback hosts (`code_cli_server::run` returns an error if `auth_token` is `None` and the host is not `127.0.0.1` / `::1` / `localhost`). When set, the token is checked in constant time on every request except `/api/health` and `/.well-known/agent-card.json`. CORS is restricted to localhost origins.
- The in-memory `ServerState::engines` pool prunes idle engines after `engine_idle_timeout` (default 30 min) and saves each one to disk before evicting. Adjust via `CODE_CLI_ENGINE_IDLE_MINS`. Don't add code paths that assume an engine handle stays valid forever — `get_engine` may rehydrate from disk on the next access.

## Documentation

In-repo docs (treat as authoritative for design intent):

- `docs/ARCHITECTURE.md`, `docs/INTERNALS.md`, `docs/AI_MAINTAINABILITY.md`
- `docs/PROVIDERS.md`, `docs/RUNTIME_MODES.md`, `docs/TOOLS.md`
- `docs/CONFIG.md`, `docs/HOOKS.md`, `docs/SKILLS.md`, `docs/API.md`, `docs/USAGE.md`

Some auxiliary docs (`docs/devwiki_graph_education_guide.md`, `.code-cli/README.md`, parts of `.claude/skills/`) are written in Korean. Read them when relevant — they capture design rationale not duplicated elsewhere.
