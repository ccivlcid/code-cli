# code-cli Internals

This document summarizes the internal systems that matter most when maintaining code-cli.

## Turn Loop

The turn loop lives in `crates/code-cli-core/src/query`.

High-level flow:

```text
build request
  -> stream provider response
  -> forward text/thinking deltas
  -> collect tool calls
  -> check permissions
  -> execute tools
  -> append tool results
  -> continue until end turn, cancellation, or safety limit
```

The loop has safety limits for repeated tool use, repeated errors, cancellation, and context pressure.

## Engine

`Engine` owns conversation state and exposes `submit()`. It produces `TurnEvent` values through a channel so the TUI, API server, and print mode can consume the same event stream.

The engine also owns:

- Current provider/model runtime context.
- Tool context.
- Session save/load.
- Cancellation state.
- Context usage estimates.

## Sessions

Sessions are saved under `~/.code-cli/sessions`. Session IDs are validated before filesystem access to avoid path traversal.

When a session is loaded, code-cli restores safe metadata and messages while preserving the current configured provider unless explicitly changed.

## Compaction

Compaction prevents requests from exceeding the model context window. The implementation trims oversized tool results and can summarize old conversation history when the retained context is too large.

The important invariant: messages added after a compaction snapshot must not be lost.

## Hooks

Hooks run external commands at lifecycle points such as user prompt submit, pre-tool use, post-tool use, and session start/end.

Blocking hooks can add context, block an action, or force the loop to continue depending on the event.

## Skills

Skills are markdown files with frontmatter. They can inject additional instructions into the model context, advertise tool preferences, and define hooks.

Skill loading is deterministic by path order. Project skills can override global skills with the same name.

## Server State

`code-cli-server` keeps an in-memory map of session IDs to `Engine` instances. REST, SSE, and WebSocket paths all route through the same core engine behavior.

The server is local-first and has no built-in bearer-token authentication. The default binding and CORS policy are intentionally localhost-only.
