# code-cli Architecture

code-cli is a Rust-native AI coding agent. It provides a local interactive TUI, a non-interactive print mode, and a local API server, all backed by the same core engine.

## Workspace

```text
code-cli
- src/main.rs          CLI entrypoint and top-level mode selection
- crates/code-cli-core      Engine, turn loop, config, sessions, hooks, memory, tasks, graph integration (wiki absorbed into RAG Graph; legacy `wiki.rs` removed)
- crates/code-cli-provider  LLM provider abstraction and provider implementations
- crates/code-cli-tools     Built-in tools, permissions, orchestration, MCP bridge, GraphQuery
- crates/code-cli-index     RAG Graph: code-symbol + policy nodes, edges, regex parser, fragmented JSON storage, auto-injection format
- crates/code-cli-tui       Ratatui application, events, rendering, commands
- crates/code-cli-server    Local REST, SSE, and WebSocket server
- crates/code-cli-mcp       MCP JSON-RPC client runtime
```

For RAG Graph v1 design and ADR see `docs/RAG_GRAPH.md`.

## Core Flow

```text
User input
  -> Engine::submit()
  -> code_cli_core::query::run_turn_loop()
  -> LlmProvider::stream_completion()
  -> StreamEvent handling
  -> tool orchestration when the model requests tools
  -> TurnEvent stream
  -> TUI, stdout, SSE, or WebSocket output
```

The important design choice is that TUI, print mode, and server mode share the same engine and tool registry. That keeps provider behavior, permission checks, tool execution, and session state consistent across entrypoints.

## Provider Layer

Providers implement `LlmProvider` in `crates/code-cli-provider/src/traits.rs`.

Supported provider shapes:

- Direct API providers, such as Anthropic and OpenAI-compatible APIs.
- Local OpenAI-compatible APIs through the `custom` provider presets.
- CLI-backed providers, such as `claude`, `codex`, `gemini`, and `agent`.

CLI-backed providers can be managed agents. In that mode, code-cli delegates the inner tool loop to the external CLI and maps its stream back into code-cli events.

## Tool Layer

Tools implement `Tool` in `crates/code-cli-tools/src/traits.rs`.

The registry owns built-in tools such as:

- File operations: Read, Write, Edit.
- Search: Grep, Glob.
- Execution: Bash.
- Web: WebFetch, WebSearch.
- Workflow: AskUser, task tools, plan/worktree tools.
- Extensions: MCP tools and LSP tools.

Every mutating or risky tool goes through permission checks before execution.

## Core State

`code-cli-core` owns:

- `Engine`: shared conversation runtime.
- `query`: model turn loop and tool-call continuation.
- `session`: save/load for `~/.code-cli/sessions`.
- `config`: global and project configuration.
- `hooks`: lifecycle command hooks.
- `skills`: skill discovery and prompt injection.
- `compaction`: context trimming and summarization.
- `memory`, `cron`, `swarm`, and task support.

## API Server

The server is local-first. By default it binds to `127.0.0.1:3100`, has no bearer-token authentication, and only allows localhost CORS origins. Passing `--host 0.0.0.0` is possible, but it intentionally logs a warning because that exposes a local automation surface.
