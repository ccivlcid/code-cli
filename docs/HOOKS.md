# code-cli Hooks

Hooks let a project run shell commands at specific code-cli lifecycle events. They are useful for policy checks, logging, environment setup, and adding context to a turn.

## Configuration Files

Loaded in precedence order:

1. `.code-cli/settings.local.json`
2. `.code-cli/settings.json`
3. `.code-cli/hooks.toml`
4. Skill frontmatter `hooks`

`settings.local.json` is intended for machine-local configuration and should not be committed.

## JSON Format

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "scripts/check-command.ps1",
            "timeout": 30,
            "blocking": true
          }
        ]
      }
    ]
  }
}
```

## Legacy TOML Format

```toml
[[pre_tool_use]]
command = "scripts/check-command.ps1"
matcher = "Bash"
timeout_secs = 30
blocking = true

[[post_tool_use]]
command = "scripts/log-tool.ps1"
matcher = ".*"
blocking = false
```

## Events

| Event | When it runs |
|---|---|
| `SessionStart` | After a TUI session starts |
| `SessionEnd` | Before session shutdown/save |
| `UserPromptSubmit` | After user input is submitted |
| `PreMessage` | Before an LLM request |
| `PostMessage` | After an LLM response |
| `PreToolUse` | Before a tool runs |
| `PostToolUse` | After a tool runs |
| `Notification` | When user attention is needed |
| `PreCompact` | Before context compaction |
| `Stop` | Before a normal turn stop |
| `SubagentStop` | When a sub-agent stops |

## Hook Responses

A blocking hook can return JSON on stdout.

Block a tool:

```json
{
  "decision": "block",
  "reason": "command is not allowed"
}
```

Approve a tool:

```json
{
  "decision": "approve"
}
```

Add context for a prompt:

```json
{
  "additionalContext": "Remember to run the project quality gate."
}
```

Non-zero exit status blocks only when the hook is configured as blocking.
