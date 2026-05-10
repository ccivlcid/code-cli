# code-cli Tools

code-cli exposes tools to the model through `code-cli-tools`.

## Permission Model

Tools are grouped by risk:

- Read-only tools can run automatically.
- Mutating tools require permission in default mode.
- Dangerous commands are blocked or require explicit approval depending on mode.
- Plan mode blocks mutating tools unless explicitly allowed.

The permission logic is part of product safety. Do not bypass it for convenience.

## Built-In Tools

| Tool | Purpose |
|---|---|
| `Read` | Read file contents |
| `Write` | Create or overwrite a file |
| `Edit` | Replace text in an existing file |
| `Grep` | Search file contents |
| `Glob` | Find files by glob pattern |
| `Bash` | Run shell commands |
| `WebFetch` | Fetch web page content |
| `WebSearch` | Search the web |
| `AskUser` | Ask the user a question from the agent flow |
| `TaskCreate` | Create a task item |
| `TaskGet` | Read a task item |
| `TaskList` | List task items |
| `TaskUpdate` | Update a task item |
| `Lsp` | Query language server features |
| `GraphQuery` | Look up Rust symbols and policy/wiki docs in the RAG graph index (see `docs/RAG_GRAPH.md`) |
| `EnterPlanMode` | Enter read-only planning mode |
| `ExitPlanMode` | Leave planning mode |
| `EnterWorktree` | Enter a task worktree |
| `ExitWorktree` | Leave a task worktree |
| `Agent` | Delegate to a sub-agent runtime |
| MCP tools | Dynamically registered tools from MCP servers |

## File Tools

File paths are validated against the current working directory. Parent-directory escapes and unsafe absolute paths are rejected.

`Read` is read-only. `Write` and `Edit` are mutating and require permission unless the current permission mode allows edits.

## Bash Tool

`Bash` runs commands in the active working directory. The command is checked for risky patterns before execution. Output is capped so a runaway command cannot consume unbounded memory.

## Search Tools

`Grep` and `Glob` are read-only. They are intended for fast codebase exploration and should be preferred over shelling out when the model only needs search results.

## Web Tools

`WebFetch` and `WebSearch` are network tools. They are useful for public documentation and current information, but should not be used to send secrets or private code to external services.

## MCP Tools

MCP servers can register additional tools at runtime. code-cli tracks the originating MCP server so those tools can be removed when the server disconnects.
