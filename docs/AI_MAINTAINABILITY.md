# AI Maintainability Guide

This project is intended to be edited by AI agents without losing production discipline.
Future agents should treat this file as the short operational contract for safe changes.

## Required Local Gate

Run this before finishing any non-trivial code change:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/quality-check.ps1
```

Use `-SkipRelease` only for quick inner-loop checks. A session-ending verification still needs
`cargo build --release`.

## Hard Rules

- Do not introduce production `unwrap()`, `expect()`, `panic!()`, `todo!()`, or `unimplemented!()`.
- Keep new functions under 40 lines unless the function is a parser/state machine and the split would make invariants harder to see.
- Keep new files under 500 lines. If a file is already over 500 lines, do not make it worse unless the change is a deliberate transitional refactor.
- Prefer explicit helper functions over adding more branching to `run_turn_loop`, provider streaming code, or TUI render/event functions.
- Any fix for retry, compaction, permissions, hooks, MCP, or path safety needs a regression test.
- Preserve unrelated dirty worktree changes. Read before editing shared files.

## High-Risk Areas

- `crates/code-cli-core/src/query/*`: turn-loop orchestration, compaction, hook continuation, tool execution.
- `crates/code-cli-tools/src/orchestration.rs`: permission behavior and tool context updates.
- `crates/code-cli-mcp/src/lib.rs`: child process lifecycle, pending JSON-RPC requests, cancellation.
- `crates/code-cli-provider/src/cli/runtime.rs` and `crates/code-cli-provider/src/cli/<vendor>/parser.rs`: delegated CLI protocol parsing, Windows `.cmd` shim arg validation (CVE-2024-24576), per-vendor stream-json translation.
- `crates/code-cli-tui/src/render/`, `crates/code-cli-tui/src/event/`, `crates/code-cli-tui/src/stream/`: rendering, input dispatch, and turn-event handlers; verify CJK width, small terminal layouts, and the streaming stable-prefix cache (`app.streaming_stable_len` must stay within bounds of `app.current_response`).

## Design Bias

Make behavior explicit and testable. A future AI agent should be able to answer:

1. What invariant does this function protect?
2. Which test fails if I break it?
3. Which command proves the workspace still works?

If the answer is unclear, add a focused test or split the code until it is clear.
