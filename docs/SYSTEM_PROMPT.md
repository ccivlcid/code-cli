# code-cli System Prompt

The system prompt sent to every provider on every turn is assembled by
[`crates/code-cli-core/src/engine/prompt.rs::build_system_prompt`] and then
extended at runtime by [`crates/code-cli-core/src/engine/runtime_context.rs`].

This document describes what code-cli injects, in what order, and how to
override the auto-detected pieces.

## Construction order (per session, at engine init)

1. **Base prompt** — `crates/code-cli-core/prompts/system.md` (verbatim).
   Generic software-engineering agent instructions; no language or
   project specifics.
2. **Environment block** — `Primary working directory`, `Platform`,
   `Shell` (cmd.exe vs bash on Windows), shell-syntax warnings, file-tool
   preference notes. Derived from `cwd`, `cfg!(windows)`, `$SHELL`.
3. **One of**:
   - **`AGENTS.md`** at the project root — injected verbatim (truncated
     at 10 KiB). Sections titled `### Required at Session Start` /
     `### Required at Session End` are stripped to prevent infinite
     tool loops.
   - **Auto-detected project persona** — only when `AGENTS.md` is
     absent. See "Auto-detected project persona" below.
4. **Git context** — current branch, working-tree clean / N
   uncommitted, last 5 commits (`git log --oneline -5`). Skipped if
   not a git repo.
5. **Language directive** — `IMPORTANT: Always respond in <Korean | …>`.
   Only emitted when `[tui].language` is non-empty and not `en`. The
   directive controls **response language only** — it does not affect
   the persona or any auto-detection.
6. **Project memory** — `~/.code-cli/memory/...` summary (`ProjectMemory::format_for_prompt`).
7. **Project config** — `.code-cli/project.toml`'s `system_prompt` field
   plus any tool aliases (`ProjectConfig::format_for_prompt`).

## Per-turn additions (every `submit`)

Built in [`engine/runtime_context.rs::build_prompt_with_context`]:

1. **Provider runtime hint** — one paragraph telling the model whether
   the turn runs through a managed CLI backend (Claude/Codex/Gemini
   CLI) or a code-cli-native API provider. Affects how the model thinks
   about tool ownership.
2. **Graph context** (`CODE_CLI_GRAPH_INJECTION` ≠ `off` and graph is
   ready) — keyword-matched nodes from the unified RAG graph
   (`code-cli-index`), formatted with an 8000-char budget and a 2000-char
   floor reserved for code symbols.
3. **Mention context** — the user message's `@path` references expanded
   into file content (deduped, capped).

The graph build kicks off in the background at engine init. Cold turns
emit no graph block; the graph is usually ready within 1–2 seconds.

## Auto-detected project persona

When `AGENTS.md` is missing, code-cli scans the project root once at
engine init for a fixed set of build / manifest marker files and
prepends a "senior \<ecosystem\> engineer" persona block. No file is
written — the block is generated dynamically each session and lives
only in memory.

### Detection table (priority order)

| Ecosystem | Marker files |
|---|---|
| Rust | `Cargo.toml` |
| Go | `go.mod` |
| Java/Kotlin (Gradle) | `build.gradle`, `build.gradle.kts`, `settings.gradle`, `settings.gradle.kts` |
| Java (Maven) | `pom.xml` |
| TypeScript | `tsconfig.json` |
| Node.js | `package.json` |
| Python | `pyproject.toml`, `setup.py`, `requirements.txt`, `Pipfile` |
| Ruby | `Gemfile` |
| PHP | `composer.json` |
| Elixir | `mix.exs` |
| Swift | `Package.swift` |
| Dart/Flutter | `pubspec.yaml` |
| C/C++ | `CMakeLists.txt`, `meson.build` |

The first matching row becomes the **primary** ecosystem. Additional
matches are listed as "Also present: …" so the model can see secondary
context (e.g. a TypeScript project that also has `package.json`).

### Sample injected block (Rust project)

```
# Project context (auto-detected)
- Primary ecosystem: Rust (markers: Cargo.toml).
- Act as a senior Rust engineer for this project. Apply Rust-idiomatic
  patterns, follow the conventions visible in the existing code, and
  respect the project's build system and tooling.
- This persona was auto-detected from the project's build manifest. An
  AGENTS.md placed at the project root overrides it.
```

### Overriding

- **Replace entirely**: drop an `AGENTS.md` at the project root. When
  present, auto-detection is **skipped** and `AGENTS.md` is injected
  in its place.
- **Disable for a single project**: write an empty `AGENTS.md`
  (or one with only your project conventions). Auto-detection still
  skips.
- **Adjust globally**: changing the persona text or the marker table
  requires editing `engine/prompt.rs::detect_ecosystems` and
  `append_project_persona`.

### What does *not* trigger auto-detection

- Response language (`[tui].language` in config) — that only controls
  the language directive at the end of the prompt, never the persona.
- Provider choice (`anthropic`/`openai`/`gemini`/...) — orthogonal to
  ecosystem detection.
- `~/.code-cli/` files — auto-persona never reads or writes anything in
  the user-global config directory.
- Project's `.code-cli/` directory — no auto-persona file is ever
  created there. The detection runs in memory each session.

## Verifying what the model sees

Inspect the assembled prompt at runtime:

- API mode: log the request body before `stream_completion`
  (`crates/code-cli-provider/src/api/...`).
- CLI mode: code-cli prepends `[System: ...]\n\n` to the user prompt
  before piping it to the CLI's stdin (or `-p` arg). See
  `crates/code-cli-provider/src/cli.rs::build_cli_prompt`.

There is no slash command to dump the system prompt yet; if you need
one, request it on the issue tracker.
