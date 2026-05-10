---
name: build-run
description: code-cli build, run, test, and deployment commands. Loaded on build/test/run operations.
trigger: code-change
---

# Build & Run

## Development Commands

```bash
cargo check            # type check (fast, use after every change)
cargo build            # debug build
cargo build --release  # release build (~10MB binary)
cargo test             # run all tests
cargo clippy           # lint (must be 0 warnings)
cargo fmt              # format code
```

## Run Modes

```bash
# Interactive TUI (default)
./target/release/code-cli
./target/release/code-cli --provider anthropic --model claude-sonnet-4

# Headless (single prompt, stdout output)
./target/release/code-cli --print -p "hello"

# API Server
./target/release/code-cli serve --port 3100
```

## Build Verification Protocol

After every code change:
1. `cargo check` — must pass with 0 errors
2. `cargo clippy` — must pass with 0 warnings

After major changes:
3. `cargo test` — all tests must pass
4. `cargo build --release` — release build must succeed

Before session end:
5. `cargo build --release` — final verification

## Windows Notes

- Shell: Git Bash auto-detected, cmd.exe fallback
- Binary: `code-cli.exe` (no `cargo install`, use `cargo build --release` + copy)
- Path separator: forward slashes in code, backslashes in Windows paths

## Environment Variables

| Variable | Purpose |
|----------|---------|
| `ANTHROPIC_API_KEY` | Anthropic API authentication |
| `OPENAI_API_KEY` | OpenAI API authentication |
| `CLAUDE_CONFIG_DIR` | Override Claude CLI config directory |

## Crate Build Order (dependency chain)

```
code-cli-provider → code-cli-tools → code-cli-core → code-cli-tui
                                     → code-cli-server
code-cli-mcp (independent)
```

Changing `code-cli-provider` triggers rebuild of everything downstream.
Changing `code-cli-tui` only rebuilds the TUI + binary.
