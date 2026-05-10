# Runtime Modes: API Mode vs Wrap Mode

code-cli has one user-facing command: `code-cli`.

The important distinction is not what the user runs. The user always runs
code-cli. The distinction is which provider runtime code-cli uses after startup:

- **API mode** (the recommended runtime for code-cli-native control, also called *API
  provider runtime*) -- code-cli talks directly to an LLM API and owns the
  full tool loop, permissions, hooks, and MCP. This is the code-cli-native
  safety model. The TUI marks official API providers as `NATIVE` and
  custom/private OpenAI-compatible API endpoints as `CUSTOM`.
- **Wrap mode** (also called *CLI provider runtime*) -- code-cli starts an
  external agent CLI such as `claude`, `codex`, `gemini`, or `agent` as a
  child process and parses its stream. The external CLI owns its own
  internal tool loop. code-cli hooks/MCP/per-tool permissions do **not** wrap
  the external CLI's internal tool calls. The TUI marks this with a `WRAP`
  badge.

> **Recommendation.** Prefer API mode unless you specifically want the
> external CLI's behaviour or authentication. Wrap mode is a coarse safety
> boundary, not a code-cli-native sandbox.

Configuration note: provider entries default to `mode = "cli"` when the field is
omitted, because early code-cli onboarding favored installed CLIs. For strict
code-cli-native control, set `mode = "api"` explicitly.

This document defines what skills, hooks, MCP, permissions, and tools mean in
each runtime.

## Short Version

| Capability | API Provider Runtime | CLI Provider Runtime |
|---|---|---|
| User command | `code-cli` | `code-cli` |
| LLM backend | Direct API call | Child process CLI |
| Examples | Anthropic API, OpenAI API, local/custom OpenAI-compatible API | Claude CLI, Codex CLI, Gemini CLI, Cursor agent CLI |
| code-cli system prompt | Sent directly as API system prompt | Embedded into the CLI prompt |
| code-cli native tools | Fully available to the model | Not directly exposed as the CLI's native tool registry |
| Tool execution owner | code-cli | External CLI |
| code-cli skills | Loaded and injected by code-cli | Loaded and injected by code-cli as prompt context |
| code-cli hooks | Full lifecycle and native tool hooks | code-cli lifecycle hooks run; external CLI internal tool hooks do not |
| code-cli MCP tools | Registered as code-cli tools and callable by the model | MCP config is owned by code-cli, but registered MCP tools are not directly exposed to the external CLI |
| Permission prompts | code-cli prompts per tool call | code-cli prompts before launching edit-capable managed CLI turns |
| Best fit | Maximum code-cli control over tools, hooks, MCP, and permissions | Reuse an installed agent CLI and its authentication/model routing |

## Runtime Ownership

code-cli always owns these startup responsibilities:

1. Parse the `code-cli` command line.
2. Load `~/.code-cli/config.toml`.
3. Determine the active provider and mode.
4. Capture the effective project working directory.
5. Initialize `~/.code-cli/` and the project `.code-cli/` directory.
6. Build the code-cli tool registry.
7. Load project memory, project config, skills, hooks, and MCP configuration.
8. Construct the system prompt.
9. Start the TUI, print mode, or local API server.

The provider runtime begins only after this code-cli-owned setup is complete.

## Provider Selection

Provider mode is configured in `~/.code-cli/config.toml`.

API provider example:

```toml
[provider]
default = "openai"

[provider.openai]
mode = "api"
model = "gpt-5.4"
api_key_env = "OPENAI_API_KEY"
```

CLI provider example:

```toml
[provider]
default = "openai"

[provider.openai]
mode = "cli"
model = "default"
```

For CLI mode, code-cli maps provider names to external binaries:

| Provider | External CLI binary |
|---|---|
| `anthropic` | `claude` |
| `openai` | `codex` |
| `gemini` | `gemini` |
| `cursor` | `agent` |

If the provider is in CLI mode, code-cli verifies that the binary exists before
starting the session.

## API Provider Runtime

The API provider runtime is the code-cli-native agent runtime.

In this mode:

1. code-cli builds a `CompletionRequest`.
2. The request includes:
   - conversation messages,
   - code-cli system prompt,
   - runtime context,
   - current working directory,
   - permission mode,
   - native code-cli tool definitions,
   - dynamically registered MCP tool definitions.
3. The API provider sends those tools to the model using the provider's native
   tool/function calling mechanism.
4. When the model emits a tool call, code-cli receives it as a tool-use event.
5. code-cli runs hooks, permissions, and the actual tool implementation.
6. code-cli appends tool results back into the conversation and continues the
   turn loop.

### API Runtime Flow

```text
User input
  -> code-cli Engine
  -> build CompletionRequest
       - system prompt
       - messages
       - code-cli tools
       - MCP tools
       - cwd
       - permission mode
  -> LLM API
  -> model emits tool call
  -> code-cli PreToolUse hooks
  -> code-cli permission check
  -> code-cli tool or MCP tool executes
  -> code-cli PostToolUse hooks
  -> tool result returned to model
  -> final assistant response
```

### What "Tools" Mean In API Runtime

In API runtime, "tools" means code-cli's own tool registry.

Examples:

- `Read`
- `Write`
- `Edit`
- `Bash`
- `Glob`
- `Grep`
- `WebFetch`
- `WebSearch`
- task tools
- LSP tools
- registered MCP server tools

The model does not run these directly. It requests them. code-cli decides whether
to run them, applies permissions and hooks, then executes them.

### What MCP Means In API Runtime

In API runtime, MCP tools are first-class code-cli tools.

Startup path:

1. code-cli reads `[mcp.<name>]` entries from config.
2. code-cli starts each MCP server as a child process.
3. code-cli asks the MCP server for its tool list.
4. code-cli registers those MCP tools into the code-cli `ToolRegistry`.
5. The model sees the registered MCP tools in the API request's tool list.
6. When the model calls one, code-cli calls the MCP server through `code-cli-mcp`.

This is the mode where MCP is fully integrated into code-cli's native tool loop.

## CLI Provider Runtime

The CLI provider runtime is a managed external agent runtime.

In this mode:

1. code-cli still builds the system prompt and runtime context.
2. code-cli starts an external CLI child process.
3. code-cli passes the prompt, cwd, and permission mode into that child process.
4. The external CLI performs its own internal reasoning and tool execution.
5. code-cli parses the external CLI's stream output and displays it as code-cli
   turn events.
6. code-cli does not re-execute external CLI tool calls through its native tool
   registry.

### CLI Runtime Flow

```text
User input
  -> code-cli Engine
  -> build runtime prompt
       - system prompt
       - skill context
       - hook/MCP configuration guidance
       - cwd
       - permission mode
  -> managed CLI preflight permission check
  -> spawn external CLI child process
       - claude / codex / gemini / agent
       - current_dir = code-cli cwd
  -> external CLI internal agent loop
  -> external CLI internal tool calls
  -> code-cli parses stream-json telemetry
  -> code-cli displays text/tool events
  -> turn completes
```

### What "Tools" Mean In CLI Runtime

In CLI runtime, there are two different tool worlds:

1. **code-cli native tools**
   - Built into code-cli.
   - Used by the API runtime.
   - Not directly handed to the external CLI as its native tool registry.

2. **External CLI internal tools**
   - Owned by `claude`, `codex`, `gemini`, or `agent`.
   - Executed inside that external CLI.
   - Reported back to code-cli as telemetry where possible.

code-cli does not take an external CLI `Read`, `Write`, or `Bash` telemetry event
and run it again through code-cli's native tool loop. Doing so would duplicate
execution and could corrupt the turn.

### Managed CLI Permission Preflight

Because external CLIs can execute their own edit-capable tools, code-cli asks a
coarse permission question before launching an edit-capable managed CLI turn in
default permission mode.

The TUI choices are:

| Choice | Meaning |
|---|---|
| `1` | Allow managed CLI edits for this turn |
| `2` | Allow managed CLI edits for this session |
| `3` | Continue read-only for this turn |

Behavior:

- `bypass` mode does not ask.
- explicit `accept-edits` mode does not ask.
- `plan` mode stays read-only.
- default mode asks when a permission UI is available.
- headless/no-permission-UI default mode falls back to read-only.

This preflight is not the same as API runtime per-tool permission checks. It is
a boundary decision before the external CLI starts.

## Skills

code-cli skills are markdown files, not external plugin invocations.

Locations:

| Scope | Path |
|---|---|
| User | `~/.code-cli/skills/<name>/SKILL.md` |
| Project | `.code-cli/skills/<name>/SKILL.md` |

### Skills In API Runtime

In API runtime:

1. code-cli loads user and project skills.
2. code-cli publishes a skill catalog into the system prompt.
3. Enabled or trigger-matched skills are injected into the system prompt.
4. Skill `tools` frontmatter can narrow the code-cli tool list for that turn.
5. Skill `hooks` frontmatter is merged into code-cli's hook manager.
6. The model uses the skill instructions while calling code-cli native tools.

### Skills In CLI Runtime

In CLI runtime:

1. code-cli still loads skills.
2. code-cli still injects skill catalog and active skill bodies into the prompt.
3. The external CLI receives that skill text as instructions.
4. The external CLI does not receive code-cli's native tool registry directly.
5. Skill `hooks` still contribute to code-cli lifecycle hooks, but not to the
   external CLI's internal tool lifecycle.

If the user asks to create a code-cli skill, the correct action is to create or
edit a `SKILL.md` file under `.code-cli/skills/` or `~/.code-cli/skills/`.

The wrong action is to invoke Claude Code's `Skill` tool, a Claude plugin alias,
or an external plugin manager. Those belong to the external CLI environment, not
to code-cli's skill system.

## Hooks

code-cli hooks are shell commands configured in code-cli files.

Configuration sources:

1. `.code-cli/settings.local.json`
2. `.code-cli/settings.json`
3. `.code-cli/hooks.toml`
4. Skill frontmatter `hooks:`

### Hook Events

code-cli supports these lifecycle events:

| Event | Meaning |
|---|---|
| `SessionStart` | TUI session started |
| `SessionEnd` | TUI session ending |
| `UserPromptSubmit` | User submitted a prompt |
| `PreMessage` | Before an LLM request |
| `PostMessage` | After an LLM response |
| `PreToolUse` | Before a code-cli native tool executes |
| `PostToolUse` | After a code-cli native tool executes |
| `Notification` | User attention is needed |
| `PreCompact` | Before automatic compaction |
| `Stop` | Before normal turn stop |
| `SubagentStop` | A code-cli sub-agent stopped |

### Hooks In API Runtime

In API runtime:

- `SessionStart` and `SessionEnd` run in the TUI lifecycle.
- `UserPromptSubmit` can add context before the request.
- `PreMessage` and `PostMessage` run around model calls.
- `PreToolUse` and `PostToolUse` run around code-cli native tool calls.
- `PreToolUse` can block a code-cli native tool call.
- `PostToolUse` can influence continuation.

This is the complete hook integration path.

### Hooks In CLI Runtime

In CLI runtime:

- `SessionStart` and `SessionEnd` still run.
- `UserPromptSubmit` still runs.
- `PreMessage` and `PostMessage` still run around the managed CLI provider call.
- `PreToolUse` and `PostToolUse` only apply to code-cli native tools.
- External CLI internal tool calls do not pass through code-cli `PreToolUse` or
  `PostToolUse`.

That means a Claude/Codex/Gemini internal `Read`, `Write`, or `Bash` operation is
not the same event as a code-cli-native `Read`, `Write`, or `Bash` tool call.

## MCP

code-cli MCP configuration lives in config files.

Example:

```toml
[mcp.filesystem]
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "C:/workspace"]
timeout_secs = 30
auto_restart = true
```

Optional keys:

- `env`
- `cwd`
- `timeout_secs`
- `auto_restart`

### MCP In API Runtime

In API runtime, registered MCP tools are part of the code-cli native tool list.

This is the intended path when the user wants an LLM to call MCP tools through
code-cli.

### MCP In CLI Runtime

In CLI runtime, code-cli may still start and manage MCP servers as part of its
own runtime, but the external CLI does not receive code-cli's native MCP tools as
its direct tool registry.

The external CLI may have its own separate MCP/plugin system. code-cli does not
treat that as code-cli MCP.

If the user asks to configure code-cli MCP, edit `~/.code-cli/config.toml` (the
global config file is the only location that currently parses `[mcp.<name>]`
entries; `.code-cli/project.toml` does not carry MCP fields). Do not invoke an
external MCP/plugin manager unless the user explicitly asks to configure that
external CLI itself.

## Practical Guidance

### When To Use API Runtime

Use API runtime when the user wants code-cli to own the agent loop.

Choose API runtime for:

- strict code-cli permission enforcement,
- code-cli `PreToolUse`/`PostToolUse` hooks around tool calls,
- code-cli MCP tool calls,
- skill tool allowlists,
- predictable tool behavior,
- server mode integrations,
- tests that assert code-cli tool behavior.

### When To Use CLI Runtime

Use CLI runtime when the user wants to reuse an external agent CLI.

Choose CLI runtime for:

- existing Claude/Codex/Gemini CLI authentication,
- external CLI model routing,
- workflows that rely on that CLI's native behavior,
- situations where a managed external agent is acceptable.

CLI runtime is useful, but it is not the code-cli-native tool loop.

## Correct Mental Model

Use this mental model:

```text
code-cli
  owns:
    - startup
    - cwd
    - config
    - skills
    - hooks
    - MCP server management
    - provider selection
    - TUI/print/server

  API provider mode:
    - code-cli owns model request
    - code-cli owns tool loop
    - code-cli owns MCP tool calls
    - code-cli owns per-tool permissions and hooks

  CLI provider mode:
    - code-cli owns prompt/cwd/permission preflight
    - external CLI owns internal agent loop
    - external CLI owns internal tool execution
    - code-cli observes/parses CLI telemetry
```

## Common Misunderstandings

### "If I run `code-cli`, does that mean all tools are code-cli tools?"

No.

It means code-cli is the entrypoint. In API runtime, model tool calls are code-cli
tools. In CLI runtime, external CLI internal tool calls belong to the external
CLI.

### "Do CLI providers use code-cli skills?"

Yes, as prompt context.

code-cli loads the skill files and injects their instructions. The external CLI
receives the resulting prompt text. It does not receive the code-cli skill system
as a native plugin runtime.

### "Do CLI providers use code-cli hooks?"

Partially.

code-cli lifecycle hooks still run. External CLI internal tool calls do not pass
through code-cli `PreToolUse`/`PostToolUse`.

### "Do CLI providers use code-cli MCP?"

Not as native code-cli tool calls.

code-cli can manage MCP servers, but the external CLI does not automatically get
those MCP tools in its own native tool registry.

### "Which runtime should I use if I need code-cli MCP tools?"

Use API provider runtime.

### "Which runtime should I use if I need Claude CLI's own behavior?"

Use CLI provider runtime, accepting that the external CLI owns its internal tool
loop.

## pen-pwa Dashboard Surface

Provider runtime is orthogonal to how the dashboard webview renders. When the
TUI `/pen-edit` command (or a model-issued `Pen` tool action) launches the
dashboard, code-cli picks one of two surfaces in this order:

1. `CODE_CLI_PEN_USE_BROWSER=1` is set → OS default browser. Mirrors the
   pre-Tauri behavior. Use this when WebView2 is not installed (some Win10
   builds), when the user wants to keep dashboard windows under their normal
   browser process, or when memory headroom matters.
2. Build has `--features tauri` and the env var is unset → in-process Tauri
   webview shell (`code-cli-pen-shell`). Spawned as a child `code-cli pen-shell --url`
   process so the webview owns its own OS main thread without competing with
   the TUI's tokio runtime.
3. Build does not have `tauri` feature → OS default browser.

The dashboard talks to the same `code-cli-pen-server` (axum HTTP/WS) regardless of
surface, so external CLI providers reaching the dashboard via curl see no
difference.

### Build prerequisites

| Build | Toolchain | Notes |
|---|---|---|
| Default (`cargo build --release`) | Rust + MSVC | TUI/print/serve modes. No Tauri runtime. |
| `--features tauri` (`cargo build --release --features tauri`) | Rust + MSVC + WebView2 runtime on the target | `build.rs` embeds a Common-Controls 6.0.0.0 manifest into the workspace `code-cli` bin (Tauri/wry transitively import `TaskDialogIndirect`, which only exists in comctl32 v6). `cargo tauri build` is **not** required. |

The npm package `code-cli` ships a Tauri-enabled prebuilt binary; users
who want the lighter no-Tauri build can build from source with default
features.

## Maintainer Checklist

When changing provider, tool, hook, skill, or MCP behavior:

1. Decide whether the behavior belongs to API runtime, CLI runtime, or both.
2. For API runtime, verify `CompletionRequest.tools` and code-cli tool execution.
3. For CLI runtime, verify the prompt/cwd/permission mode passed to the child
   process.
4. Do not assume external CLI internal tool calls pass through code-cli native
   tool hooks.
5. Do not tell the model to use external plugin tools for code-cli skills, hooks,
   or MCP.
6. Add regression tests for both paths when behavior can be confused.
