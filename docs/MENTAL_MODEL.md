# code-cli Mental Model

code-cli has many features, but the product should feel like one predictable
loop:

```text
Turn
  -> model reasons with project context
  -> tools run under code-cli policy
  -> optional sub-agents run in the background
  -> edits, commands, checks, and metrics are summarized
  -> user can inspect, approve, cancel, retry, undo, or continue
```

The product rule is simple: every action belongs to a turn, and every risky
action must be visible or recoverable.

## The Five Things Users Need To Know

### 1. Turn

A turn starts when the user submits a prompt. code-cli sends the conversation,
runtime context, tools, skills, and project hints to the selected provider.

A turn may contain:

- plain model text
- tool calls such as `Read`, `Edit`, `Write`, `Bash`, `GraphQuery`, or MCP tools
- permission prompts
- sub-agent activity
- verification/check results
- final response metrics

Use normal chat for most coding tasks.

### 2. Tool

A tool is a concrete operation code-cli can execute.

- `GraphQuery` locates code symbols and policy/wiki nodes.
- `Read`, `Grep`, and `Glob` inspect the workspace.
- `Edit` and `Write` mutate files.
- `Bash` runs shell commands.
- MCP tools come from configured MCP servers.

In API-provider runtime, code-cli owns the tool loop: the model requests a tool
and code-cli decides whether it may run.

### 3. Permission

Permission mode controls what can happen without asking:

| Mode | Meaning |
| --- | --- |
| `default` | Read-only tools are automatic; edits/shell/network/agents ask first. |
| `accept-edits` | File edits are allowed; shell/network/agents still ask. |
| `bypass` | Trust the agent to run tools without prompts. Use carefully. |
| `plan` | Read-only planning mode. Mutating tools are blocked. |

The TUI also supports diff approval for file edits, so even an otherwise
allowed edit can be shown before it is applied.

### 4. Sub-agent

Sub-agents are delegated work inside the same product loop.

Use them when the work is naturally parallel or benefits from independent
perspectives:

- `/plan <task>`: read-only consensus planning.
- `/debug <bug>`: read-only debugging perspectives.
- `/swarm <task1; task2; ...>`: parallel task execution.
- `/subagent <task>` or the `Agent` tool: one delegated agent.

A sub-agent is not magic. It still runs through the same safety, progress,
cancellation, and recovery model where code-cli owns the native tool loop.

### 5. Recovery

Coding agents fail. A good product makes failures visible and recoverable.

Primary recovery commands:

| Command | Use when |
| --- | --- |
| `/changes` | You want to inspect file changes. |
| `/undo` | You want to revert the most recent edit entry. |
| `/undo-turn` | You want to revert all edits from the latest turn group. |
| `/checkpoints` | You want to see edit groups by turn before choosing recovery. |
| `/retry-subagents` | A retryable sub-agent failed. |
| `Ctrl+C` | Current foreground/background work should stop. |

The Activity panel should answer three questions for failures:

1. What failed?
2. Why did it fail?
3. What can I do next?

## Choosing The Right Mode

| User intent | Recommended path |
| --- | --- |
| "Understand this repo/file" | Normal chat; model should use `GraphQuery`, `Read`, `Grep`, `Glob`. |
| "Make a small change" | Normal chat in `default` or `accept-edits`. |
| "Plan a risky refactor" | `/plan` first, then execute after review. |
| "Debug a confusing failure" | `/debug` for independent read-only hypotheses. |
| "Do several independent tasks" | `/swarm` with clear task boundaries. |
| "Run with no prompts" | `bypass`, only in trusted repos. |
| "Avoid all writes" | `plan`. |

## API Runtime vs CLI Runtime

This distinction matters for trust.

### API Provider Runtime

code-cli talks directly to the model API and owns:

- native tool registry
- per-tool permissions
- hooks around tool execution
- MCP tool calls
- edit journal and turn grouping

This is the strongest code-cli-native safety model.

### CLI Provider Runtime

code-cli launches an external CLI such as Claude, Codex, Gemini, or Cursor Agent.

code-cli still owns:

- startup
- cwd
- prompt construction
- skills as prompt context
- coarse edit preflight
- TUI display

The external CLI owns its own internal tool loop. code-cli can observe parsed
telemetry, but native code-cli hooks/MCP/per-tool permissions do not wrap every
internal external-CLI operation. Treat CLI mode as a coarse safety boundary, not
as a full code-cli-native sandbox.

The TUI marks this as a CLI boundary so users do not confuse it with the
code-cli-native API runtime.

## Product Promise

code-cli should be judged by these promises:

- The user can see what the agent is doing.
- The user can stop unsafe or unwanted execution.
- File edits are inspectable and recoverable.
- Failures produce actionable next steps.
- Provider differences are explicit, not hidden.
- Important UI states are protected by tests.
