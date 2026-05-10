# Contributing to code-cli

Thanks for your interest in improving `code-cli`. This document is the short
contract for contributing.

## Ground rules

1. **Open an issue before a large change.** For anything beyond a small
   fix or doc tweak, file an issue first so we can agree on direction. PRs
   that drop a large refactor without prior discussion are likely to be
   asked to split.
2. **Be respectful.** This project follows the
   [Code of Conduct](./CODE_OF_CONDUCT.md). Harassment, personal attacks,
   or discriminatory language are not tolerated.
3. **MIT license.** By contributing you agree your contribution is
   licensed under the [MIT License](./LICENSE).

## Project layout

`code-cli` is a Rust workspace. The dependency direction is enforced
manually — please don't introduce cycles.

| Crate | Responsibility |
|---|---|
| `code-cli-provider` | `LlmProvider` trait, SSE, rate limiting, OAuth polling. |
| `code-cli-index` | RAG graph, tree-sitter parsers, symbol/edge index. |
| `code-cli-tools` | `Tool` trait, built-in tools, permissions, MCP bridge, orchestration. |
| `code-cli-core` | `Engine`, turn loop, sessions, hooks, skills, memory, compaction. |
| `code-cli-tui` | Ratatui TUI, slash commands, mention picker, themes. |
| `code-cli-server` | REST + SSE + WebSocket localhost API. |
| `code-cli-mcp` | MCP JSON-RPC stdio client. |

The user-facing binary is `code-cli`. See
[docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) and
[CLAUDE.md](./CLAUDE.md) for the full picture.

## Local workflow

Required pre-commit gate (Windows):

```powershell
powershell -ExecutionPolicy Bypass -File scripts/quality-check.ps1
```

This runs `cargo fmt --check` → `cargo check` → `cargo clippy -D warnings`
→ `cargo test` → `cargo build --release`. Use `-SkipRelease` for inner-loop
iterations, but the final pass must include the release build.

Individual commands:

```bash
cargo check --workspace
cargo test --workspace
cargo test -p code-cli-core <test_name>     # single crate / single test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo build --release
```

## Hard rules (enforced by hook)

The Edit/Write hook at `.claude/hooks/check-code-length.sh` will **block**
on these in production code (outside `#[cfg(test)]` / `#[test]`):

- `unwrap()` — use `?`, `unwrap_or_default()`, or `anyhow::Context::context()`.
- `expect("...")` — same replacement.
- `panic!(...)` — same replacement.

It also **warns** on:

- Functions over 40 lines.
- Files over 500 lines.

In addition (see `docs/AI_MAINTAINABILITY.md`):

- No `todo!()` or `unimplemented!()` in production code.
- Don't make a >500-line file worse without a deliberate transitional
  refactor reason.
- Any fix touching retry, compaction, permissions, hooks, MCP, or path
  safety **must** add a regression test.
- Prefer extracting helpers over piling more branches into `run_turn_loop`,
  provider streaming, or TUI render/event functions.
- Preserve unrelated dirty worktree changes; read shared files before
  editing.

## High-risk areas

Extra care + tests required when touching:

- `crates/code-cli-core/src/query/*` — turn-loop orchestration, compaction,
  hook continuation, tool execution.
- `crates/code-cli-tools/src/orchestration.rs` — permission flow and tool
  context updates.
- `crates/code-cli-mcp/src/lib.rs` and submodules — child process
  lifecycle, pending JSON-RPC requests, cancellation.
- `crates/code-cli-provider/src/cli/runtime.rs` and per-vendor
  `cli/<vendor>/parser.rs` — delegated CLI protocol parsing, Windows shim
  arg validation (CVE-2024-24576), and per-vendor stream-json translation.
- `crates/code-cli-tui/src/render/`, `event/`, `stream/` — verify CJK width
  behavior and small-terminal layouts. The streaming stable-prefix cache
  needs explicit guards on every byte-slice path.

## Conventions

- Crate name prefix: `code-cli-`. User-facing binary: `code-cli`.
- Errors: `thiserror` enums in library crates, `anyhow::Result` in
  app/binary code, `ToolResult::error()` from tool implementations
  (never panic from a tool).
- Async: `tokio::fs` / `tokio::process` for I/O, `tokio::sync::Mutex/RwLock`
  (not `std::sync`) when a lock is held across `.await`,
  `tokio_util::sync::CancellationToken` for cancellation,
  `mpsc::unbounded_channel` for event streams.
- `///` doc comments on all public APIs.

## Commit and PR style

- One logical change per commit. Don't bundle unrelated cleanups.
- First line: short imperative subject (≤72 chars). Blank line. Body
  explains *why* the change was needed.
- Reference issues with `Closes #123` / `Refs #123` when applicable.
- PRs should pass `quality-check.ps1` locally before review.
- For non-trivial fixes, include a regression test that fails before the
  fix and passes after.

## Adding a new tool

1. Create `crates/code-cli-tools/src/<name>.rs` and implement `Tool`
   (`name`, `description`, `input_schema`, `call`). Override
   `is_concurrency_safe()` and `is_read_only()` if applicable.
2. `pub mod <name>;` in `crates/code-cli-tools/src/lib.rs`.
3. Register it in `build_tool_registry` in `src/main.rs`.
4. Permissions and hook firing happen in
   `code-cli-tools/src/orchestration.rs` — verify destructive tools route
   through them.

## Adding a new provider

For an HTTP API provider:

1. Create `crates/code-cli-provider/src/api/<name>.rs` (or
   `api/<name>/` directory) implementing `LlmProvider`. Handle SSE parsing
   and tool_use / function-call conversion.
2. `pub mod <name>;` in `crates/code-cli-provider/src/api.rs`.
3. Add the provider name to `code_cli_core::config::KNOWN_PROVIDERS` and
   wire creation in `code-cli-core/src/provider_factory.rs`.

For a managed CLI provider:

1. Create `crates/code-cli-provider/src/cli/<name>/mod.rs` exposing
   `pub(super) fn config() -> CliConfig`.
2. If the CLI emits a custom stream-json shape, add
   `crates/code-cli-provider/src/cli/<name>/parser.rs`.
3. Add a match arm in `cli/mod.rs` and `cli/parser.rs`. Add a
   constructor in `cli.rs` for `CliProvider::for_provider`.
4. Add the provider to `code_cli_core::config::KNOWN_PROVIDERS` and
   `provider_factory.rs`.

## Reporting bugs and security issues

- **General bugs**: open an issue with reproduction steps, expected vs
  actual behavior, and `code-cli --version` output.
- **Security issues**: do not file a public issue. Instead, see
  `SECURITY.md` (or email the address listed there) for the private
  disclosure channel.

Thank you for contributing.
