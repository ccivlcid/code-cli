# code-cli Skills

Skills are markdown instruction bundles that code-cli can add to the model context. They help project maintainers encode repeatable workflows, tool guidance, and domain-specific rules.

## Locations

| Scope | Path |
|---|---|
| User | `~/.code-cli/skills/<name>/SKILL.md` |
| Project | `.code-cli/skills/<name>/SKILL.md` |

The directory form is preferred because it can include supporting files such as `scripts/` and `references/`.

## File Format

Each skill is a markdown file with YAML frontmatter.

```markdown
---
name: rust-quality
description: Rust build, lint, and test workflow
triggers: [rust, cargo, test]
tools: [Bash, Read, Grep]
hooks:
  post_tool_use:
    - command: "echo tool finished"
      matcher: "Bash"
      blocking: false
---

# Rust Quality

Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
and `cargo test --workspace` before reporting completion.
```

## Frontmatter

| Field | Required | Purpose |
|---|---:|---|
| `name` | yes | Stable skill name |
| `description` | no | Catalog description shown to the model |
| `triggers` | no | Words that can activate the skill for a turn |
| `tools` | no | Tool guidance for the model |
| `hooks` | no | Lifecycle hooks merged into the hook manager |

## Activation

Skills can be used in three ways:

- Explicit enablement through TUI commands such as `/skill enable <name>`.
- Trigger matching when the user prompt contains configured trigger words.
- Slash expansion using `/<skill-name>`.

Project skills take precedence over user skills when names collide.
