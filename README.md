# code-cli

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://www.rust-lang.org)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](./CONTRIBUTING.md)

> Local-first Rust coding agent that finds code by structure, not by string matching.

`code-cli` indexes your codebase as a graph: symbol nodes, LSP-backed call
edges, and reverse "who calls X" lookup. That graph is exposed to the model as
a first-class tool. A grep-first agent often has to scan many files before it
can answer a code-location question; `code-cli` can answer "where is X
defined", "who calls X", and "what does X depend on" with one structural
lookup.

`code-cli` runs locally as a single Rust binary, supports multiple LLM
providers, and includes a localhost API server for automation, editor
experiments, and CI.

---

## Why code-cli

`code-cli`'s core bet is simple: code agents become faster and more accurate
when they can use structured code intelligence instead of treating a
repository as a pile of text files.

| Capability | code-cli today | Common grep-first agent |
|---|---|---|
| Symbol-aware code search | Yes, local graph index | Usually text search first |
| Reverse call lookup | Yes, "who calls X" graph query | Usually manual grep and file reads |
| LSP-backed code intelligence | Yes, model-callable tool surface | Usually hidden in IDE or unavailable |
| Multi-provider runtime | API providers plus CLI wrap mode | Often tied to one hosted runtime |
| Local-first execution | Single Rust binary | Often Node, Python, or hosted app stack |
| Verify feedback loop | Configurable `[verify]` command | Product-specific or manual |
| Local automation API | REST, SSE, and WebSocket server | Often none or product-specific |
| Hooks and permissions | Tool lifecycle hooks plus permission prompts | Varies widely |
| Per-turn undo safety | Edit journal and `/undo` | Often git-only or manual revert |

The differentiator is the first three rows. Provider support, hooks, and API
server are necessary table stakes; structural code understanding is the reason
to choose `code-cli`.

### How the graph helps

```text
Question: "who calls Engine::submit?"

Without code-cli:
  Glob **/*.rs -> Grep "Engine::submit" -> Read multiple matched files
  Result: more tool calls, more context tokens, more chance of reading noise.

With code-cli:
  GraphQuery { query: "Engine::submit", edge_traversal: 1, direction: "inbound" }
  Result: caller file, line, and signature in one structural lookup.
```

See [docs/RAG_GRAPH.md](./docs/RAG_GRAPH.md) for the full design: v1 symbol
index, v2 LSP-backed call graph, reverse direction lookup, kill-switch, and
storage layout.

---

## Install

### From source (any platform)

```bash
git clone https://github.com/<your-org>/code-cli.git
cd code-cli
cargo install --path .
```

Or use the self-install command from inside this repo:

```bash
code-cli install
```

`code-cli install` builds a release binary and copies it to `~/.cargo/bin`.
On Windows, the MSVC toolchain is required.

### Prerequisites

- Rust 1.85 or newer (the workspace pins `rust-version = "1.85"` and uses
  edition 2024).
- For Windows: MSVC build tools (`link.exe`).
- Optional: a configured LLM provider — set up via the first run wizard.

---

## Quick start

```bash
# Interactive TUI (default)
code-cli

# One-shot, headless, no session saved
code-cli --print -p "explain crates/code-cli-core/src/engine.rs"

# Headless and saved (resumable)
code-cli exec "draft a release note from the last 5 commits"
code-cli exec resume last "now polish the wording for the changelog"

# Local automation API
code-cli serve --host 127.0.0.1 --port 3100
```

| Mode | Command | Use it for |
|---|---|---|
| Interactive TUI | `code-cli` | Day-to-day pair programming. |
| Headless print | `code-cli --print -p "your prompt"` | Scripts, CI, one-shot tasks. |
| Headless exec | `code-cli exec "your prompt"` | Non-interactive work that should save context. |
| Headless resume | `code-cli exec resume last "next task"` | Continue the latest saved session. |
| Local API server | `code-cli serve` | REST, SSE, and WebSocket automation. |

If no config exists, run `code-cli` once interactively so the setup wizard
creates `~/.code-cli/config.toml`.

---

## Provider modes

`code-cli` supports two runtime modes per provider:

- **API mode** (recommended): `code-cli` owns the tool loop, permissions,
  hooks, and MCP. This is the full native safety model.
- **Wrap mode** (managed external CLI): `code-cli` launches `claude`, `codex`,
  `gemini`, or `agent` as a child process and parses its stream. The external
  CLI owns its internal tool execution; `code-cli` hooks and permissions do
  not wrap those internal calls. The TUI marks this mode with a `limited`
  badge.

See [docs/RUNTIME_MODES.md](./docs/RUNTIME_MODES.md) for the exact ownership
matrix and [docs/PROVIDERS.md](./docs/PROVIDERS.md) for supported providers.

---

## Validation

`code-cli` ships multiple no-API-key validation layers that prove product
behavior without depending on model randomness or paid API calls.

| Validation | Command | What it proves |
|---|---|---|
| CI verification entrypoint | `powershell -ExecutionPolicy Bypass -File scripts\ci\verify.ps1` | Runs format, workspace check, workspace tests, the unified eval report, and writes artifact-ready CI/PR summaries. |
| Unified local report | `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1` | Runs the no-API-key local proof suite and emits JSON/Markdown scorecards. |
| Locate-symbol benchmark | `powershell -ExecutionPolicy Bypass -File scripts\bench\locate-symbol.ps1 -FailOnMiss` | The local graph can find known symbols and report speed/token-shape metrics versus grep. |
| Cold-start benchmark | `powershell -ExecutionPolicy Bypass -File scripts\bench\cold-start.ps1 -Iterations 5` | Fresh child processes measure time to first visible event and turn completion without API keys. |
| Refactor benchmark | `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss` | The AstEdit structural-edit path can rewrite a fixture, preserve skipped files, journal changes, and keep the fixture buildable. |
| Deterministic product evals | `cargo test -p code-cli-core --test product_eval -- --nocapture` | The core agent loop can analyze, edit one file, edit multiple files, deny unsafe writes, and recover from verify feedback. |

Benchmark outputs are written under `evals/results/` and intentionally ignored
by git. See [docs/BENCHMARKS.md](./docs/BENCHMARKS.md).

---

## Build, test, lint

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo build --release
```

The required local pre-commit gate is:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/quality-check.ps1
```

---

## Documentation

Start here:

- [Mental model](./docs/MENTAL_MODEL.md) — the one product loop.
- [Usage](./docs/USAGE.md) — install, configure, run.
- [RAG graph](./docs/RAG_GRAPH.md) — the differentiator, end to end.
- [Runtime modes](./docs/RUNTIME_MODES.md) — API vs Wrap mode safety boundary.
- [Provider capability matrix](./docs/PROVIDER_CAPABILITY_MATRIX.md) — exact provider/mode support.
- [Benchmarks](./docs/BENCHMARKS.md) — what we measure and how.

Reference:

- [Architecture](./docs/ARCHITECTURE.md), [Internals](./docs/INTERNALS.md)
- [API](./docs/API.md), [Providers](./docs/PROVIDERS.md), [Tools](./docs/TOOLS.md)
- [Config](./docs/CONFIG.md), [Hooks](./docs/HOOKS.md), [Skills](./docs/SKILLS.md)
- [System prompt](./docs/SYSTEM_PROMPT.md), [AI maintainability](./docs/AI_MAINTAINABILITY.md)

---

## Contributing

We welcome issues and pull requests. Before opening one, please read:

- [CONTRIBUTING.md](./CONTRIBUTING.md) — workflow, coding rules, commit style.
- [CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md) — community expectations.

In short: run `quality-check.ps1`, keep the diff focused, add a regression
test for any fix in retry / compaction / permissions / hooks / MCP / path
safety, and don't bypass the `unwrap`/`expect`/`panic!` block in the
`Edit/Write` hook.

---

## License

Released under the [MIT License](./LICENSE). See [NOTICE.md](./NOTICE.md) for
third-party assets bundled with the binary.
