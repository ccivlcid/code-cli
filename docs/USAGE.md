# code-cli Usage

## Install

From a repository checkout:

```bash
cargo install --path .
```

Or, from inside the repository:

```bash
code-cli install
```

`code-cli install` builds `cargo build --release`, copies the binary to `~/.cargo/bin`, and reports whether that directory is on `PATH`.

Windows requires the MSVC Rust toolchain and Visual Studio Build Tools with the C++ workload.

## First Run

Start the TUI:

```bash
code-cli
```

If no config exists, code-cli runs the setup wizard and writes `~/.code-cli/config.toml`.
After setup, run `/init guide` inside the TUI for a safe first path. It shows
the current project root, provider/model, API-vs-CLI runtime, permission mode,
and the recommended read-only first task.

For non-interactive use, config must already exist:

```bash
code-cli --print -p "explain this project"
```

## Provider Selection

Use the configured default provider:

```bash
code-cli
```

Override provider or model for a run:

```bash
code-cli --provider openai
code-cli --provider anthropic --model claude-sonnet-4-6
code-cli --provider custom --model qwen2.5-coder
```

Provider names are:

- `anthropic`
- `openai`
- `gemini`
- `cursor`
- `custom`

For local LLMs, use `custom`. In the TUI, choose **Custom / Local Endpoint** to
enter the URL, optional key, and fetch/select models. In headless CLI mode,
configure `[provider.custom].base_url` in `~/.code-cli/config.toml` first.

## Headless Mode

```bash
code-cli --print -p "summarize src/main.rs"
```

Headless mode prints assistant text to stdout and tool/progress information to stderr.

## API Server

```bash
code-cli serve --host 127.0.0.1 --port 3100
```

The server is local-only by default. It is intended for local integrations and development tools.

Quick health check:

```bash
curl http://127.0.0.1:3100/api/health
```

Create a session and stream a message:

```bash
SESSION=$(curl -s -X POST http://127.0.0.1:3100/api/sessions | jq -r '.id')
curl -N -X POST "http://127.0.0.1:3100/api/sessions/$SESSION/messages" \
  -H "Content-Type: application/json" \
  -d '{"content":"hello"}'
```

## Common TUI Commands

| Command | Purpose |
|---|---|
| `/help` | Show commands |
| `/clear` | Clear current conversation view |
| `/compact` | Compact conversation context |
| `/cost` | Show token and cost information |
| `/model` | Show or change model |
| `/provider` | Show or change provider |
| `/init guide` | Show first-run guidance and safe next commands |
| `/save` | Save current session |
| `/sessions` | Browse saved sessions |
| `/resume <id>` | Resume a saved session |
| `/memory` | Show stored memory |
| `/remember <key> <value>` | Store memory |
| `/forget <key>` | Remove memory |
| `/approve` | Configure tool approval mode |
| `/skill` | List skills |
| `/hook` | List hook configuration |
| `/mcp` | Manage MCP servers |
| `/exit` | Exit |

## Configuration Locations

- Global config: `~/.code-cli/config.toml`
- User skills: `~/.code-cli/skills/<name>/SKILL.md`
- Sessions: `~/.code-cli/sessions`
- Project config: `.code-cli/project.toml`
- Project hooks: `.code-cli/settings.json`, `.code-cli/settings.local.json`, or `.code-cli/hooks.toml`
