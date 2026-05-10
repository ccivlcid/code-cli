# code-cli Providers

Providers implement the `LlmProvider` trait in `crates/code-cli-provider`.

For exact runtime ownership rules, see [Runtime Modes](./RUNTIME_MODES.md).
For the provider-by-provider feature table, see [Provider Capability Matrix](./PROVIDER_CAPABILITY_MATRIX.md).
Those documents explain which mode owns tools, skills, hooks, MCP, and
permissions.

## Source Layout

The `code-cli-provider` crate is organised by transport, with each managed CLI
vendor getting its own directory:

```text
code-cli-provider/src/
api/                       direct HTTP API providers
  anthropic.rs             Anthropic Messages API (native SSE)
  openai/                  OpenAI Chat Completions + compatible endpoints
    mod.rs                 OpenAiProvider struct + LlmProvider impl
    endpoint.rs            base-URL routing
    limits.rs              per-model context window + max output token tables
    request.rs             messages/tools/multimodal request body shaping
    streaming.rs           SSE StreamEvent decoding + tool-call assembly
cli/                       managed CLI providers
  mod.rs                   CliProvider struct + LlmProvider impl + dispatchers
  runtime.rs               spawn_cli_stream, line decode, JSON-prefix recovery
  command.rs               resolve_binary_path, detect_cli
  config.rs                CliConfig struct
  parser.rs                top-level event dispatcher
  telemetry.rs             CliParserState
  telemetry_value.rs       shared JSON-extraction helpers
  claude/                  Claude CLI vendor support
  codex/                   Codex CLI vendor support
  gemini/                  Gemini CLI vendor support
  cursor.rs                Cursor `agent` CLI support
  fallback.rs              default config for unrecognised CLI binaries
oauth_usage/               Anthropic OAuth quota polling
rate_limit.rs              streaming rate-limit header parsing
registry.rs                ProviderRegistry
streaming.rs               StreamEvent re-export utilities
traits.rs                  LlmProvider trait
types.rs                   ApiMessage, ContentBlock, StreamEvent, ...
lib.rs
```

Adding a managed CLI means adding `cli/<name>/mod.rs`, optionally adding
`cli/<name>/parser.rs`, then wiring the provider through `cli/mod.rs` and
`cli/parser.rs`. Adding an HTTP API provider means adding `api/<name>.rs` or an
`api/<name>/` module and declaring it in `api.rs`.

## Supported Providers

`mode` defaults to `"cli"` when omitted. To use direct API calls, set
`mode = "api"` explicitly.

| Provider | Implementation | Available modes | Default CLI binary |
|---|---|---|---|
| `anthropic` | Anthropic Messages API or Claude CLI | API or CLI | `claude` |
| `openai` | OpenAI-compatible Chat Completions or Codex CLI | API or CLI | `codex` |
| `custom` | User-supplied or local OpenAI-compatible base URL | API only | n/a |
| `gemini` | Gemini OpenAI-compatible API or Gemini CLI | API or CLI | `gemini` |
| `cursor` | Cursor `agent` CLI; manual OpenAI-compatible API path exists | CLI in picker; API manual/experimental | `agent` |

## Runtime Capability Matrix

The detailed provider-by-provider table lives in [Provider Capability Matrix](./PROVIDER_CAPABILITY_MATRIX.md).

code-cli exposes provider runtimes with explicit badges in the TUI:

| Capability | `NATIVE` API | `CUSTOM` API | `WRAP` CLI |
|---|---|---|---|
| Runtime owner | code-cli | code-cli | External CLI |
| Native tool calling | full | endpoint-dependent | none |
| code-cli per-tool permissions | full | full | preflight only |
| code-cli hooks around tool calls | full | full | lifecycle only; not internal CLI tools |
| code-cli MCP tools | full | full | not exposed as external CLI native tools |
| Usage/token reporting | full | endpoint-dependent | parsed telemetry only when emitted |
| Rate-limit metadata | full where upstream sends headers | endpoint-dependent | usually unavailable |
| Image input | provider-dependent | endpoint-dependent | CLI-dependent |
| Local/private deployment | usually no | yes | CLI-dependent |

Use `NATIVE` or `CUSTOM` when you need code-cli-native safety, hooks, MCP, and
tool auditability. Use `WRAP` when you deliberately want to reuse an installed
agent CLI and accept that the external CLI owns its internal tool loop.

## Authentication

code-cli resolves API credentials in this order:

1. Environment variable configured by `api_key_env`.
2. Inline `api_key` from config.
3. Supported local CLI credentials when available.
4. Interactive setup wizard in TUI mode.

Prefer environment variables for secrets. Inline keys are useful for local
experiments but should not be committed.

## API Providers

API providers use code-cli's native agent runtime. code-cli sends native tool
definitions to the model, receives tool calls back from the provider, applies
permissions and hooks, executes the tool or MCP call, and feeds the result back
into the turn loop.

Use API mode when you need code-cli to fully own tool execution, MCP calls,
`PreToolUse`/`PostToolUse` hooks, and per-tool permission enforcement.

### Anthropic

```toml
[provider.anthropic]
mode = "api"
model = "claude-sonnet-4-6"
api_key_env = "ANTHROPIC_API_KEY"
```

### OpenAI

```toml
[provider.openai]
mode = "api"
model = "gpt-5.4"
api_key_env = "OPENAI_API_KEY"
```

### Custom / Local OpenAI-Compatible APIs

```toml
[provider]
default = "custom"

[provider.custom]
mode = "api"
model = "qwen2.5-coder"
base_url = "http://localhost:11434"
```

Custom Endpoint is the local LLM path. Ollama, LM Studio, llama.cpp server,
vLLM, private gateways, and hosted OpenAI-compatible gateways all use
`provider.custom`.

## CLI Providers (Wrap Mode)

> Also called **Wrap mode** in user-facing docs and the TUI. The provider runs
> an external agent CLI as a child process; code-cli wraps the stream but does
> not own the external CLI's internal tool loop. Prefer **API mode** for
> code-cli-native hooks, MCP, and per-tool permissions.

CLI providers spawn an external command and parse its stream back into code-cli
events. This is useful when the external tool owns authentication and model
routing, but it is less uniform than direct API mode.

Examples:

- `claude`
- `codex`
- `gemini`
- `agent`

CLI providers are managed external agent backends. code-cli still owns startup,
cwd, skills prompt injection, lifecycle hooks, MCP configuration, and permission
preflight. The external CLI owns its own internal tool loop. Its internal
`Read`, `Write`, `Bash`, or MCP/plugin calls do not become code-cli-native tool
calls and do not pass through code-cli's `PreToolUse`/`PostToolUse` hooks.

Treat CLI mode as a coarse safety boundary:

| Surface | API provider mode | CLI provider mode |
|---|---|---|
| Tool definitions | code-cli supplies native tools | External CLI supplies or owns its own tools |
| Per-tool permissions | code-cli enforces each native tool call | code-cli can preflight the turn, but internal CLI actions are governed by that CLI |
| Hooks | code-cli wraps native tool calls | Hooks do not wrap internal external-CLI actions |
| MCP | code-cli MCP tools are native tool calls | External CLI MCP/plugin behavior is outside code-cli's native tool loop |
| Evidence in UI/API | Native `tool_start`/`tool_result` events | Parsed telemetry only when the CLI emits a supported stream shape |

Do not describe a CLI-mode edit, shell command, or MCP call as "approved by
code-cli per-tool permissions" unless code-cli emitted the matching native tool
event. For maximum safety and auditability, use API mode.
