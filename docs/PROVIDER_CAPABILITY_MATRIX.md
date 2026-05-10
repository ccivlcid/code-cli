# Provider Capability Matrix

Last audited: 2026-05-07.

This document records what code-cli actually supports per provider runtime. It is
based on the current implementation, not on vendor marketing claims.

Primary evidence:

- `crates/code-cli-provider/src/types.rs`: `ProviderCapabilities` and runtime badges.
- `crates/code-cli-core/src/provider_factory.rs`: provider name -> API/CLI implementation mapping.
- `crates/code-cli-provider/src/api/anthropic.rs`: Anthropic Messages API runtime.
- `crates/code-cli-provider/src/api/openai/`: OpenAI-compatible request and SSE runtime.
- `crates/code-cli-provider/src/cli.rs` and `crates/code-cli-provider/src/cli/*`: managed CLI wrap runtime.

## Capability levels

| Level | Meaning |
|---|---|
| Full | code-cli owns the feature path end to end for this runtime. |
| Partial | code-cli has an integration path, but support depends on endpoint, model, or CLI telemetry. |
| None | code-cli does not expose this capability in that runtime. |

Important distinction: this matrix is about code-cli runtime ownership. It does
not guarantee that every selected model supports every upstream feature. For
example, image input can be wired correctly by code-cli while still being
rejected by a text-only model.

## Runtime summary

| Runtime badge | Used by | Ownership | Best use |
|---|---|---|---|
| NATIVE | Official direct APIs: Anthropic, OpenAI, Gemini-compatible, manually configured Cursor API | code-cli owns model request, native tool loop, hooks, permissions, MCP, and verify feedback | Accurate, auditable coding-agent behavior |
| CUSTOM | User/local OpenAI-compatible endpoints | code-cli owns the loop, but endpoint compatibility varies | Local/private models, Ollama, vLLM, LM Studio, llama.cpp server, gateways |
| WRAP | Claude CLI, Codex CLI, Gemini CLI, Cursor `agent` CLI | External CLI owns its internal tool loop; code-cli preflights and parses telemetry | Reuse existing CLI auth/routing when native control is less important |

## Provider-by-provider matrix

| Provider | Mode | Badge | Implementation | Tool calling | Permissions | Hooks | MCP | Usage | Rate limits | Image input | Local/private | Product score |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `anthropic` | `api` | NATIVE | Anthropic Messages API | Full | Full | Full | Full | Full | Full when headers are sent | Full runtime, model-dependent | No | 5/5 |
| `openai` | `api` | NATIVE | OpenAI Chat Completions | Full | Full | Full | Full | Full via streamed usage | Full when headers are sent | Full runtime, model-dependent | No | 5/5 |
| `gemini` | `api` | NATIVE | Gemini OpenAI-compatible endpoint | Full in code-cli, endpoint-sensitive | Full | Full | Full | Full if endpoint emits usage | Partial | Partial, endpoint/model-dependent | No | 4/5 |
| `cursor` | `api` | NATIVE | OpenAI-compatible Cursor endpoint | Full in code-cli, endpoint-sensitive | Full | Full | Full | Full if endpoint emits usage | Partial | Partial, endpoint/model-dependent | No | 3/5 manual |
| `custom` | `api` | CUSTOM | Configured OpenAI-compatible base URL | Partial, endpoint-dependent | Full after model emits tool calls | Full | Full | Partial | Partial | Partial | Full | 3/5 |
| `anthropic` | `cli` | WRAP | `claude --print --output-format=stream-json` | None as code-cli-native tools | Partial preflight only | Partial lifecycle only | None as code-cli-native tools | Partial parsed telemetry | Partial parsed telemetry | Partial CLI-dependent | Partial | 2/5 for native control |
| `openai` | `cli` | WRAP | `codex exec --json` | None as code-cli-native tools | Partial preflight only | Partial lifecycle only | None as code-cli-native tools | Partial parsed telemetry | Partial parsed telemetry | Partial CLI-dependent | Partial | 2/5 for native control |
| `gemini` | `cli` | WRAP | `gemini --output-format=stream-json` | None as code-cli-native tools | Partial preflight only | Partial lifecycle only | None as code-cli-native tools | Partial parsed telemetry | Partial parsed telemetry | Partial CLI-dependent | Partial | 2/5 for native control |
| `cursor` | `cli` | WRAP | `agent --print --output-format=stream-json` | None as code-cli-native tools | Partial preflight only | Partial lifecycle only | None as code-cli-native tools | Partial generic telemetry | Usually none | Partial CLI-dependent | Partial | 2/5 for native control |

Product score here means "how good this mode is for code-cli-native coding-agent
control," not how good the upstream model is. A WRAP provider can be very useful
for user convenience, but it is intentionally weaker for code-cli's own safety,
observability, MCP, and benchmarkable tool loop.

## Feature-by-feature interpretation

### Tool calling

API mode is the accurate path. code-cli sends its native `ToolDefinition` list to
the provider. Tool calls come back as `ToolUseStart`, `ToolUseInputDelta`, and
`ToolUseComplete`, then code-cli executes the requested tool.

WRAP mode is different. External CLI tool calls are telemetry only:

- they may appear as `ExternalToolStart` / `ExternalToolResult`,
- code-cli does not re-run them through its native registry,
- code-cli must not claim those internal calls were approved by per-tool native
  permissions.

### Permissions

API mode has full per-tool permission enforcement because code-cli receives the
tool call before execution.

WRAP mode has a coarse preflight boundary. In default/plan-like paths, code-cli
asks before launching an edit-capable managed CLI turn. After that, the external
CLI owns internal actions. Several CLI integrations deliberately pass permissive
vendor flags so the child process does not block on prompts that code-cli cannot
answer inside the stream.

### Hooks

API mode runs `PreToolUse` and `PostToolUse` around code-cli native tools.

WRAP mode still runs code-cli lifecycle and message-level hooks, but external CLI
internal tools do not pass through code-cli `PreToolUse` / `PostToolUse`.

### MCP

API mode registers MCP server tools into code-cli's `ToolRegistry`, so the model
can call them through code-cli.

WRAP mode does not expose code-cli MCP tools as the external CLI's native tool
registry. The external CLI may have its own plugin/MCP system, but that is not
code-cli MCP.

### Usage and rate-limit telemetry

API mode has the strongest telemetry path. Anthropic and OpenAI-compatible
providers parse upstream usage and rate-limit metadata when the upstream sends
it.

WRAP mode depends on vendor stream-json. Claude, Codex, and Gemini have
vendor-aware parsers. Cursor currently uses the generic parser path, so telemetry
is less detailed.

### Image input

API mode has request-body support for image blocks:

- Anthropic uses the Anthropic image content block shape.
- OpenAI-compatible APIs use data URL `image_url` parts.

CUSTOM and WRAP are endpoint/CLI/model dependent. The safe product claim is
"wired by code-cli where the runtime supports it," not "guaranteed for every
model."

## Configuration examples

### Best native-control default

```toml
[provider]
default = "anthropic"

[provider.anthropic]
mode = "api"
model = "claude-sonnet-4-6"
api_key_env = "ANTHROPIC_API_KEY"
```

### OpenAI native-control path

```toml
[provider]
default = "openai"

[provider.openai]
mode = "api"
model = "gpt-5.4"
api_key_env = "OPENAI_API_KEY"
```

### Local/private model path

```toml
[provider]
default = "custom"

[provider.custom]
mode = "api"
model = "qwen2.5-coder"
base_url = "http://localhost:11434"
api_key_env = "CUSTOM_API_KEY"
```

For local endpoints that do not require a key, leave `CUSTOM_API_KEY` unset.
code-cli treats `custom` as optional-key.

### CLI wrap path

```toml
[provider]
default = "openai"

[provider.openai]
mode = "cli"
model = "default"
```

Use this when you want the installed `codex` CLI to own authentication and
model routing. Do not use it when you need strict code-cli-native tool auditing.

## Gaps found during this audit

1. **Cursor API is implemented but not first-class in the picker.**
   `provider_factory.rs` can create a Cursor OpenAI-compatible API provider,
   but the TUI provider picker currently exposes Cursor only as CLI. Treat
   Cursor API as manual/experimental until the picker and docs make it a
   first-class row.

2. **Custom endpoint compatibility has a local smoke test.**
   `crates/code-cli-provider/tests/custom_api_smoke.rs` runs a fake
   OpenAI-compatible SSE server and verifies request serialization, streamed
   tool-call assembly, tool-result request shape, and usage parsing without
   external network access. Endpoint-specific behavior can still vary for real
   Ollama, vLLM, LM Studio, llama.cpp, and gateway deployments.

3. **Capability precision is runtime-level, not model-level.**
   `ProviderCapabilities::native_api()` marks image input as full for native
   API runtimes. That is correct for code-cli's request path, but a selected
   upstream model may still reject images. UI wording should avoid promising
   model-level support until model discovery exposes that metadata.

4. **WRAP mode is useful but should not be benchmarked as code-cli-native.**
   It is a compatibility/runtime convenience path. Product benchmarks for
   code-cli's own accuracy, permissions, hooks, MCP, and verify loop should use
   API/CUSTOM mode.

## Product recommendation

For feature completeness, speed, and accuracy claims, prioritize in this order:

1. NATIVE API providers for public benchmark claims.
2. Broader CUSTOM endpoint fixtures for the local/private model story.
3. WRAP CLI polish only where it improves user convenience or migration.

Do not build new advanced features primarily for WRAP mode first. That would
optimize the least controllable runtime. code-cli's strongest product argument is
that it owns the structured code-intelligence loop; that argument is strongest
in API and CUSTOM runtimes.
