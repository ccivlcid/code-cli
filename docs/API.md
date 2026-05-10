# code-cli Local API

code-cli exposes a local API when started with `code-cli serve`.

```bash
code-cli serve --host 127.0.0.1 --port 3100
```

Default bind address: `127.0.0.1:3100`.

Security model:

- **Loopback bind (`127.0.0.1` / `::1` / `localhost`)** -- auth is optional. With no token, every request is accepted; with a token, every request must carry it.
- **Non-loopback bind** -- a bearer token is **required**. Startup fails fast otherwise.
- Pass the token via `--auth-token <TOKEN>` or the `CODE_CLI_AUTH_TOKEN` environment variable.
- When auth is enabled, every route except `GET /api/health` requires the header `Authorization: Bearer <TOKEN>`. Missing/invalid tokens return `401 Unauthorized`.
- CORS allows localhost origins only.
- **Single-tenant only.** The current auth model uses one shared token; there is no per-user identity, session ownership, workspace whitelist, audit log, or per-user quota. Multi-tenant / team-host work is captured in [`SERVE_ROADMAP.md`](./SERVE_ROADMAP.md) and is **not yet started**.

Example (non-loopback):

```bash
CODE_CLI_AUTH_TOKEN="$(openssl rand -hex 32)" \
  code-cli serve --host 0.0.0.0 --port 3100
```

## Routes

### Health

```http
GET /api/health
```

Response:

```json
{ "status": "ok" }
```

### Tools

```http
GET /api/tools
```

Returns the registered tool definitions.

### Create Session

```http
POST /api/sessions
```

Response:

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "session_id": "550e8400-e29b-41d4-a716-446655440000"
}
```

### List Sessions

```http
GET /api/sessions
```

Response shape:

```json
{
  "sessions": []
}
```

### Get Session

```http
GET /api/sessions/{id}
```

Returns provider, model, cwd, message count, and timestamps for the session when available.

### Delete Session

```http
DELETE /api/sessions/{id}
```

Response:

```json
{ "deleted": true }
```

### Save Sessions

```http
POST /api/sessions/save
```

Saves in-memory server sessions.

Response:

```json
{ "saved": 1 }
```

### Stream Session Message

```http
POST /api/sessions/{id}/messages
Content-Type: application/json
```

Request:

```json
{
  "content": "hello"
}
```

Response: `text/event-stream`.

Events are JSON payloads in SSE `data:` frames. Common event types include:

- `text_delta`
- `thinking_delta`
- `tool_start`
- `tool_progress`
- `tool_result`
- `usage`
- `rate_limits`
- `verify_outcome`
- `worktree_changed`
- `permission_required`
- `done`
- `error`

### Chat

```http
POST /api/chat
Content-Type: application/json
```

Request:

```json
{
  "message": "hello",
  "session_id": "optional-existing-session-id"
}
```

Response:

```json
{
  "session_id": "...",
  "response": "...",
  "tool_calls": []
}
```

`/api/chat` is a convenience JSON endpoint. Tool permission prompts are denied automatically in this path.

### WebSocket

Session WebSocket:

```text
WS /api/sessions/{id}/ws
```

Compatibility WebSocket:

```text
WS /api/ws
```

Client messages:

```json
{ "type": "submit", "content": "hello" }
```

```json
{ "type": "cancel" }
```

```json
{
  "type": "permission_response",
  "tool_use_id": "toolu_...",
  "answer": "allow"
}
```

`answer` may be `allow`, `always_allow`, or `deny`.

Server messages use the top-level `type` field and include text deltas, tool events, usage snapshots, final metrics, permission requests, cancellation, and errors.

## Streaming Event Payloads

SSE and WebSocket expose the same logical turn stream, but the wire envelopes differ:

- SSE wraps each payload in a `data:` frame and sets the SSE event name.
- WebSocket sends one JSON object per message with a top-level `type` field.
- `usage` and final `done.metrics` have the same JSON shape on both transports.
- Some tool payloads are more compact on WebSocket than on SSE. See the WebSocket mapping table below.

### SSE event names

| SSE event | Payload `type` | Meaning |
| --- | --- | --- |
| `text_delta` | `text_delta` | Visible assistant text chunk. |
| `thinking_delta` | `thinking_delta` | Provider thinking/reasoning chunk when available. |
| `tool_start` | `tool_start` | A code-cli-native tool or external CLI telemetry tool started. |
| `tool_progress` | `tool_progress` | Progress message from a long-running tool. |
| `tool_result` | `tool_result` | Tool completed, failed, or was blocked. |
| `usage` | `usage` | Live cumulative token-usage snapshot from the active turn when available. |
| `rate_limits` | `rate_limits` | Provider quota/rate-limit snapshot when available. |
| `verify_outcome` | `verify_outcome` | Automatic or manual verification command result. |
| `worktree_changed` | `worktree_changed` | Files changed during the turn. |
| `permission_required` | `permission_required` | Interactive permission is required; clients must answer over WebSocket or use the TUI. |
| `done` | `done` | Turn finished; includes final `usage` and `metrics` on normal completion. |
| `error` | `error` | Non-fatal or terminal error surfaced to the client. |

### Common SSE payloads

#### `text_delta`

```json
{
  "type": "text_delta",
  "text": "partial assistant text"
}
```

#### `thinking_delta`

```json
{
  "type": "thinking_delta",
  "text": "provider thinking text"
}
```

#### `tool_start`

```json
{
  "type": "tool_start",
  "id": "toolu_123",
  "tool": "Read",
  "input": {
    "file_path": "C:/repo/src/main.rs"
  }
}
```

#### `tool_progress`

```json
{
  "type": "tool_progress",
  "message": "running cargo check --workspace"
}
```

#### `tool_result`

```json
{
  "type": "tool_result",
  "tool_use_id": "toolu_123",
  "tool": "Read",
  "summary": "1\tfn main() {}",
  "output": "1\tfn main() {}\n[1 lines total, showing 1-1]",
  "is_error": false
}
```

Blocked tools and denied permissions are also `tool_result` events with `is_error: true`.

#### `usage`

```json
{
  "type": "usage",
  "usage": {
    "input_tokens": 1200,
    "output_tokens": 80,
    "cache_read_tokens": null,
    "cache_creation_tokens": null
  }
}
```

A live `usage` payload is the cumulative usage observed so far for the active turn. Providers do not report usage consistently: some send it only near the end, some send multiple partial snapshots, and some omit cache counters. Clients should treat absent live usage as unknown and use `done.usage` as the final accounting when present.

Token fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `input_tokens` | `number` | Reported prompt/input tokens. Defaults to `0` when the provider does not report usage. |
| `output_tokens` | `number` | Reported completion/output tokens. Defaults to `0` when the provider does not report usage. |
| `cache_read_tokens` | `number \| null` | Provider-reported prompt-cache reads, if available. |
| `cache_creation_tokens` | `number \| null` | Provider-reported prompt-cache writes/creation, if available. |

#### `rate_limits`

```json
{
  "type": "rate_limits",
  "rate_limits": {
    "provider": "openai",
    "buckets": [
      {
        "name": "requests",
        "limit": 5000,
        "remaining": 4990,
        "used_percent": 1,
        "reset_after_secs": 60
      }
    ]
  }
}
```

Fields may be `null` when a provider does not report that part of the quota state.

#### `verify_outcome`

```json
{
  "type": "verify_outcome",
  "command": "cargo check --workspace",
  "iteration": 1,
  "max_iterations": 2,
  "outcome": {
    "exit_code": 0,
    "output": "...",
    "success": true,
    "cancelled": false,
    "timed_out": false
  }
}
```

Verification output is truncated by code-cli before being injected back into the model or streamed to clients.

#### `worktree_changed`

```json
{
  "type": "worktree_changed",
  "paths": ["src/main.rs"]
}
```

#### `done`

```json
{
  "type": "done",
  "usage": {
    "input_tokens": 1200,
    "output_tokens": 160,
    "cache_read_tokens": null,
    "cache_creation_tokens": null
  },
  "metrics": {
    "provider": "openai",
    "model": "gpt-5.4",
    "total_ms": 4200,
    "first_response_ms": 350,
    "output_tokens_per_second": 38.1
  }
}
```

Final `done` fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `usage` | `TokenUsage` | Final accumulated token usage for the turn. Values can be zero/null when the provider does not report usage. |
| `metrics.provider` | `string` | Provider implementation name for the turn. |
| `metrics.model` | `string` | Active model string for the turn. |
| `metrics.total_ms` | `number` | Wall-clock milliseconds from turn-loop start until normal completion. |
| `metrics.first_response_ms` | `number \| null` | Milliseconds until the first non-empty text delta or tool start. `null` means no first response was observed before completion. |
| `metrics.output_tokens_per_second` | `number \| null` | `output_tokens / total_seconds`. `null` when output tokens are `0` or duration cannot be measured. |

On a normal turn, `done.usage` and `done.metrics` are the authoritative final payload for dashboards and logs. If an SSE stream closes before the engine emits `TurnComplete`, the server may emit a fallback `done` payload containing only `{ "type": "done" }`; clients must tolerate missing `usage` and `metrics` in that abnormal-close path.

#### `error`

```json
{
  "type": "error",
  "message": "Permission required for 'Write'. Change mode with /approve."
}
```

### WebSocket server message mapping

WebSocket clients should switch on the top-level `type` field. The current server emits these message shapes:

| WebSocket `type` | Shape |
| --- | --- |
| `text_delta` | `{ "type": "text_delta", "text": "..." }` |
| `tool_start` | `{ "type": "tool_start", "tool": "Read" }` |
| `tool_progress` | `{ "type": "tool_progress", "message": "..." }` |
| `tool_result` | `{ "type": "tool_result", "tool": "Read", "summary": "...", "is_error": false }` |
| `usage` | `{ "type": "usage", "usage": { ...TokenUsage } }` |
| `verify_outcome` | `{ "type": "verify_outcome", "command": "...", "iteration": 1, "max_iterations": 2, "outcome": { ... } }` |
| `worktree_changed` | `{ "type": "worktree_changed", "paths": ["src/main.rs"] }` |
| `permission_required` | `{ "type": "permission_required", "id": "...", "tool_use_id": "...", "tool": "Write", "description": "...", "input_summary": "...", "payload": { ... } }` |
| `done` | `{ "type": "done", "usage": { ...TokenUsage }, "metrics": { ...ResponseMetrics } }` |
| `error` | `{ "type": "error", "message": "..." }` |

Notes:

- WebSocket currently does not emit `thinking_delta`; SSE does.
- WebSocket `tool_start` intentionally omits the SSE-only `id` and `input` fields.
- WebSocket `tool_result` intentionally omits the SSE-only `tool_use_id` and `output` fields.
- If a WebSocket turn task ends before `TurnComplete`, the server sends a fallback `done` with default zero usage and empty/default metrics. Treat this as an abnormal-close sentinel, not a successful provider metric.

Client-to-server messages:

```json
{ "type": "submit", "content": "fix the failing test" }
```

```json
{ "type": "cancel" }
```

```json
{
  "type": "permission_response",
  "tool_use_id": "toolu_123",
  "answer": "allow"
}
```

`answer` may be:

- `allow`: allow once,
- `always_allow`: allow this tool for the session,
- `deny`: deny and return an error tool result to the model.

### Client guidance

A robust streaming client should:

1. Render `text_delta` as it arrives.
2. Show `tool_start` immediately so users know the agent is acting.
3. Treat `tool_result.is_error` as actionable failure state, not just log text.
4. Update live token/throughput UI from `usage` when present.
5. Read final accounting from `done.usage` and `done.metrics`.
6. Tolerate missing or default final metrics on abnormal-close fallback `done` messages.
7. Support `cancel` for long-running turns.
8. If using WebSocket, implement `permission_response`; if using SSE-only, configure a non-interactive permission mode or expect permission-required turns to stop.
