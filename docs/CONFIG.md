# code-cli Configuration

code-cli reads global user config and optional project config.

## File Locations

| File | Purpose |
|---|---|
| `~/.code-cli/config.toml` | User-wide provider, TUI, MCP, and LSP config |
| `.code-cli/project.toml` | Project-local config (system_prompt, disabled_tools, auto_approve_tools, aliases, model, language) |
| `.code-cli/settings.json` | Project hook config |
| `.code-cli/settings.local.json` | Local, gitignored hook config |
| `.code-cli/hooks.toml` | Legacy project hook config |

## Basic Config

```toml
[provider]
default = "anthropic"

[provider.anthropic]
mode = "api"
model = "claude-sonnet-4-6"
api_key_env = "ANTHROPIC_API_KEY"

[tui]
theme = "dark"
vim_mode = false
language = "en"
```

## Provider Entries

Each provider entry supports:

| Key | Type | Purpose |
|---|---|---|
| `mode` | string | `api` or `cli` |
| `model` | string | Default model for this provider |
| `api_key_env` | string | Environment variable containing the API key |
| `api_key` | string | Inline API key. Prefer environment variables for real secrets. |
| `base_url` | string | OpenAI-compatible API base URL for `custom` |

## Examples

### Anthropic API

```toml
[provider]
default = "anthropic"

[provider.anthropic]
mode = "api"
model = "claude-sonnet-4-6"
api_key_env = "ANTHROPIC_API_KEY"
```

### OpenAI API

```toml
[provider.openai]
mode = "api"
model = "gpt-5.4"
api_key_env = "OPENAI_API_KEY"
```

### Custom / Local OpenAI-Compatible API

```toml
[provider]
default = "custom"

[provider.custom]
mode = "api"
model = "qwen2.5-coder"
base_url = "http://localhost:11434"
```

Custom Endpoint is also the local LLM path. Ollama, LM Studio, llama.cpp server,
vLLM, private gateways, and hosted OpenAI-compatible gateways all use
`provider.custom`.

In the TUI, choose **Custom / Local Endpoint**. code-cli asks for the base URL,
then an optional key, then fetches models from that endpoint.

### Hosted Custom OpenAI-Compatible API

```toml
[provider.custom]
mode = "api"
model = "my-model"
base_url = "https://example.com/v1"
api_key_env = "CUSTOM_API_KEY"
```

### CLI-Backed Provider

```toml
[provider.openai]
mode = "cli"
model = "default"
```

CLI mode delegates work to an installed external CLI such as `codex`.

## MCP Servers

```toml
[mcp.filesystem]
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "C:/workspace"]
timeout_secs = 30
auto_restart = true
```

Optional keys:

- `env`: environment variables for the MCP server.
- `cwd`: working directory for the MCP process.
- `timeout_secs`: request timeout.
- `auto_restart`: restart crashed servers when possible.

## LSP Servers

```toml
[lsp.rust-analyzer]
command = "rust-analyzer"
args = []
extensions = ["rs"]
```

LSP tools use these definitions to start language servers for matching file extensions.
