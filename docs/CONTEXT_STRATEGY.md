# code-cli Context Strategy

Date: 2026-05-08

This document records the current context-handling assessment and the intended
fix direction for code-cli's native API providers, custom OpenAI-compatible
providers, and wrapped external CLI providers.

## Executive Summary

code-cli should treat **code-cli-owned context** as the default for every runtime.

- Native API providers are stateless. code-cli must send the complete structured
  request context on every turn.
- Wrapped CLI providers should be treated as stateless child workers by default.
  code-cli should pack the relevant context into the prompt and should prevent
  the external CLI from building a hidden parallel session history.
- External CLI native resume/continue can be useful, but it should be an
  explicit experimental mode because code-cli cannot fully inspect, compact, or
  score context owned by the external CLI.

Current overall score: **64 / 100**.

The product has the right high-level building blocks: sessions, auto-compaction,
request estimates, prompt-too-long recovery, provider capability metadata, and
WRAP CLI prompt packing. The main risk is that these pieces do not yet share one
single packaging/estimation model, so displayed context usage, auto-compaction
decisions, and actual provider payloads can diverge.


## Implementation Update - 2026-05-08

The first safety pass has been implemented in source:

- Empty compaction summaries now fail compaction instead of silently dropping
  older messages.
- Token estimation is shared through `code-cli-provider::token_estimator` for text,
  content blocks, messages, and tool schemas.
- `context_budget` and `compaction` now use the shared estimator for message
  and tool-schema accounting.
- WRAP CLI prompt trimming now trims by estimated tokens, not raw character
  count.
- WRAP CLI auto-compaction estimates no longer count native code-cli tool
  schemas, and Gemini CLI system-prompt omission is reflected.
- Custom OpenAI-compatible providers support `context_window`,
  `max_output_tokens`, and `max_tokens_field` configuration. Unknown custom
  defaults are conservative: 32k context / 8k output / `max_tokens`.
- Claude WRAP default args include `--no-session-persistence` and still avoid
  `--continue` / `--resume`.
- Session save now sanitizes only the persisted copy: oversized text/tool-result
  blocks keep head and tail with an explicit omitted-byte marker, and oversized
  inline images are replaced by metadata notes so session JSON remains loadable.
  Live in-memory context is not trimmed by this save-time path.
- First `ContextPackageEstimate` pass is implemented in
  `crates/code-cli-core/src/context_package.rs`. The TUI context budget display and
  auto-compaction now use the same runtime-aware package estimate, including
  WRAP CLI tool-schema omission and Gemini CLI system-prompt omission.

Still open:

- Extend `ContextPackageEstimate` into prompt-too-long recovery reporting,
  request-construction diagnostics, context health scoring, and any future
  native external CLI context mode.

## Runtime Ownership Matrix

| Runtime | Context owner | Desired default | Notes |
|---|---|---|---|
| Anthropic API | code-cli | Structured full context | Sends `messages`, `system`, and `tools` directly. |
| OpenAI API | code-cli | Structured full context | Converts system prompt into the first OpenAI `system` message. |
| Gemini API via OpenAI-compatible | code-cli | Structured full context | Uses OpenAI-compatible wire format; model limits need careful maintenance. |
| Custom API | code-cli, conservative | Structured context with explicit limits | Unknown local/private endpoints need configurable limits. |
| Claude CLI WRAP | code-cli | Stateless external worker | Add `--no-session-persistence` to avoid hidden Claude session history. |
| Codex CLI WRAP | code-cli | Stateless external worker | Already uses `codex exec --ephemeral`. |
| Gemini CLI WRAP | code-cli | Stateless external worker | Already omits duplicate code-cli system prompt because Gemini injects its own. |
| Native external CLI resume | External CLI | Experimental only | code-cli context UI and compaction become approximate. |

## Current API Context Behavior

### Anthropic API

File: `crates/code-cli-provider/src/api/anthropic.rs`

code-cli sends:

```json
{
  "model": "...",
  "max_tokens": 1234,
  "stream": true,
  "messages": [...],
  "system": "...",
  "tools": [...]
}
```

This is the correct model for Anthropic Messages API. Anthropic API mode is
stateless, so code-cli is the source of truth for the conversation context.

### OpenAI / Gemini / Custom API

File: `crates/code-cli-provider/src/api/openai/request.rs`

code-cli sends OpenAI-compatible Chat Completions:

```json
{
  "model": "...",
  "messages": [
    {"role": "system", "content": "..."},
    ...
  ],
  "max_completion_tokens": 1234,
  "stream": true,
  "stream_options": {"include_usage": true},
  "tools": [...]
}
```

The structure is generally correct for OpenAI-compatible APIs. The weakness is
not the message conversion; the weakness is provider-limit configuration for
custom endpoints and the common token estimator used before request creation.

## Current WRAP CLI Context Behavior

File: `crates/code-cli-provider/src/cli.rs`

WRAP CLI mode flattens code-cli's structured session history into a text prompt:

```text
[System: ...]

Conversation context from this code-cli session:
User: ...
Assistant: ...

Current user request:
...
```

Vendor-specific behavior:

- Claude CLI currently runs `claude --print --output-format=stream-json ...`.
- Codex CLI runs `codex exec --json --ephemeral -`.
- Gemini CLI runs headless stream-json, receives prompt through stdin, and does
  not receive code-cli's full system prompt because Gemini CLI injects its own
  coding-agent prompt and tool schema.

Important rule: default WRAP CLI mode should not use `claude --continue`,
`claude --resume`, or `codex exec resume`. Doing so would create hidden external
context that code-cli cannot accurately inspect, score, compact, or replay.

## Key Problems

### P0: Compaction can silently drop older context on empty summary

File: `crates/code-cli-core/src/compaction.rs`

Current behavior:

```rust
if summary_text.is_empty() {
    return Ok(to_keep.to_vec());
}
```

This is dangerous. If the summarizer returns an empty response, code-cli drops
the older messages without preserving a summary. This is silent data loss.

Required behavior:

```rust
if summary_text.trim().is_empty() {
    anyhow::bail!("compaction summary was empty");
}
```

Compaction failure should preserve the existing messages and report a status
event.

### P0: Token estimation is inconsistent and weak for CJK text

Files:

- `crates/code-cli-core/src/context_budget.rs`
- `crates/code-cli-core/src/compaction.rs`
- `crates/code-cli-provider/src/cli.rs`

Problem:

- `context_budget.rs` has a more conservative text estimator.
- `compaction.rs` still estimates text as roughly `text.len() / 4`.
- CLI prompt trimming converts token budget into `budget_tokens * 4` characters,
  which can heavily over-allow Korean, Japanese, Chinese, emoji, and other dense
  text.

Required direction:

Create one shared estimator and use it everywhere:

```rust
pub fn estimate_text_tokens(text: &str) -> usize;
pub fn estimate_content_block_tokens(block: &ContentBlock) -> usize;
pub fn estimate_message_tokens(messages: &[ApiMessage]) -> usize;
pub fn estimate_tool_schema_tokens(tools: &[ToolDefinition]) -> usize;
```

The same estimator must drive:

- API request budget checks
- WRAP CLI prompt packing
- TUI context usage display
- auto-compaction thresholds
- prompt-too-long recovery trimming
- session health scoring

### P0: Actual payload policy and auto-compaction policy diverge

Files:

- `crates/code-cli-core/src/engine.rs`
- `crates/code-cli-core/src/query/auto_compact.rs`

`Engine::try_context_usage_breakdown()` knows WRAP CLI providers do not receive
native code-cli tool schemas:

```rust
include_native_tools: false
```

But `auto_compact.rs` currently estimates all provider requests with:

```rust
registry.tool_definitions_for(...)
```

That means WRAP CLI mode may compact too early because it counts native tool
schemas that are not actually sent to the external CLI.

Required direction: introduce one `ContextPackageEstimate` path used by both UI
and auto-compaction.

### P1: Custom API model limits are too optimistic

File: `crates/code-cli-provider/src/api/openai/limits.rs`

Unknown OpenAI-compatible models currently default to a 128k context window.
That may be reasonable for some OpenAI models, but it is too optimistic for
local or private custom endpoints such as Ollama, LM Studio, vLLM, or internal
gateways.

Required configuration:

```toml
[provider.custom]
mode = "api"
model = "qwen2.5-coder"
base_url = "http://localhost:11434"
context_window = 32768
max_output_tokens = 8192
```

`ProviderEntry` should grow optional overrides:

```rust
pub context_window: Option<u32>,
pub max_output_tokens: Option<u32>,
```

For `custom`, unknown defaults should be conservative, preferably 32k unless
the user configures otherwise.

### P1: OpenAI-compatible token limit field may need configuration

File: `crates/code-cli-provider/src/api/openai/request.rs`

code-cli always sends:

```json
"max_completion_tokens": ...
```

Some OpenAI-compatible endpoints still expect:

```json
"max_tokens": ...
```

This affects context management because output reservation is part of the input
budget calculation. If the endpoint ignores or rejects the field, code-cli's
budget model no longer matches the actual request behavior.

Recommended config:

```toml
[provider.custom]
max_tokens_field = "max_tokens" # or "max_completion_tokens"
```

Defaults:

- `openai`: `max_completion_tokens`
- `gemini` OpenAI-compatible: keep current behavior unless proven otherwise
- `custom`: likely safer as `max_tokens`

### P1: Session files can grow without bound

File: `crates/code-cli-core/src/engine/session.rs`

Current save behavior clones all messages:

```rust
session.messages = messages.clone();
```

Long tool results, command logs, and base64 image content can make session JSON
large. This hurts session listing, resume startup, and future request packing.

Required direction:

- Do not silently lose important context.
- But add save-time safe trimming for huge tool results.
- Preserve heads/tails and explicit omitted byte counts.
- Consider keeping original artifacts separately only when needed.

## Proposed Architecture: Context Package

Introduce a single packaging/estimate abstraction in core.

Example shape:

```rust
pub enum ContextRuntime {
    NativeApi,
    CustomApi,
    WrapCliStateless,
    WrapCliNative,
}

pub struct ContextPackageEstimate {
    pub runtime: ContextRuntime,
    pub system_prompt_sent: bool,
    pub native_tools_sent: bool,
    pub system_tokens: usize,
    pub message_tokens: usize,
    pub tool_tokens: usize,
    pub wrapper_tokens: usize,
    pub total_tokens: usize,
    pub active_budget_tokens: usize,
}
```

The estimate must answer one question:

> What will this runtime actually send to the model?

### Native API package

- Send structured `messages`.
- Send system prompt.
- Send native tool schemas.
- Estimate `system + messages + tools + request overhead`.

### Custom API package

- Same as Native API, but limit and tool compatibility should be conservative.
- Respect user-configured context window and max output overrides.

### WRAP CLI stateless package

- Send flattened prompt text.
- Include system prompt only if the wrapped CLI config says so.
- Do not count native code-cli tool schemas.
- Disable or avoid external CLI persistence by default.

### WRAP CLI native package

Experimental only.

- Do not replay code-cli's full conversation context into the prompt.
- Send only the current user request plus minimal metadata.
- Store external CLI session id in code-cli's session metadata.
- Display context usage as approximate/unavailable because the external CLI owns
  the hidden history.

## External CLI Native Resume Policy

Do not make this the default.

Bad default behavior:

```text
code-cli session history
  + external CLI native session history
  + flattened code-cli prompt
  = duplicate context and invisible state
```

This breaks:

- context UI accuracy
- compaction reliability
- replayability
- auditability
- user trust

If implemented, use explicit config:

```toml
[provider.anthropic]
mode = "cli"
context_owner = "native-cli" # experimental
```

Default:

```toml
context_owner = "code-cli"
```

## Prioritized Roadmap

### P0

1. Fix empty-summary compaction data loss.
2. Add shared token estimator and remove `text.len() / 4` context logic.
3. Add `ContextPackageEstimate` and use it for:
   - context UI (implemented first pass on 2026-05-08)
   - auto-compaction (implemented first pass on 2026-05-08)
   - prompt-too-long recovery
   - provider request estimates
4. In WRAP CLI estimates, do not count native code-cli tool schemas. (Implemented first pass on 2026-05-08.)

### P1

5. Add custom provider context window and max output overrides.
6. Add custom provider max-token field configuration.
7. Make CLI prompt trimming token-estimate based, not character-count based.
8. Add `--no-session-persistence` to Claude WRAP default args.
9. Add save-time safe trimming for oversized tool results and image blocks.

### P2

10. Add optional experimental external CLI native context mode.
11. Add UI warning when external CLI owns hidden context.
12. Add a session context health score:
    - green: under 60%
    - yellow: 60-80%
    - orange: 80-90%
    - red: over 90% or estimate unavailable

## Revised Score

| Area | Score |
|---|---:|
| Anthropic API context structure | 8 / 10 |
| OpenAI API context structure | 7 / 10 |
| Gemini API via OpenAI-compatible | 6 / 10 |
| Custom API context stability | 4 / 10 |
| WRAP CLI context consistency | 5 / 10 |
| Common compaction/token estimate | 5 / 10 |
| Overall | 64 / 100 |

The main architectural direction is sound: code-cli should own context by
default. The fixes are mostly about making every subsystem use the same
runtime-aware context package, and making estimates conservative enough for
Korean/CJK text, custom endpoints, large tool outputs, and long-running
sessions.
