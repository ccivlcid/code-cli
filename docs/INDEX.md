# code-cli Documentation Index

This directory contains user and maintainer documentation for code-cli.

## Start Here

- [Usage](./USAGE.md): install, configure, and run code-cli.
- [Mental model](./MENTAL_MODEL.md): one product model for turns, tools, permissions, sub-agents, and recovery.
- [Config](./CONFIG.md): `~/.code-cli/config.toml`, project config, MCP, LSP, and TUI options.
- [Providers](./PROVIDERS.md): Anthropic, OpenAI, custom/local APIs, and CLI-backed providers.
- [Provider capability matrix](./PROVIDER_CAPABILITY_MATRIX.md): exact provider/mode support for tools, permissions, hooks, MCP, telemetry, and local endpoints.
- [System prompt](./SYSTEM_PROMPT.md): what code-cli injects every turn, including the auto-detected project persona (Rust / Java / Python / ...).
- [Runtime modes](./RUNTIME_MODES.md): exact API-vs-CLI ownership for tools, skills, hooks, MCP, and permissions.
- [Tools](./TOOLS.md): built-in tool behavior and permission model.

## Development References

- [Architecture](./ARCHITECTURE.md): workspace layout and core flow.
- [Internals](./INTERNALS.md): turn loop, sessions, compaction, hooks, memory, and server state.
- [API](./API.md): local REST, SSE, and WebSocket API.
- [Skills](./SKILLS.md): project and user skill files.
- [Hooks](./HOOKS.md): lifecycle hooks and configuration formats.
- [AI maintainability](./AI_MAINTAINABILITY.md): quality gates for AI-assisted development.
- [RAG Graph](./RAG_GRAPH.md): code-side retrieval (symbol index, call graph, embeddings), vision, and v1 ADR.
- [Release checklist](./RELEASE_CHECKLIST.md): repeatable quality gate and smoke-test checklist.

- [Benchmarks](./BENCHMARKS.md): the five product metrics code-cli tracks and how they are measured.
- [Product roadmap](./PRODUCT_ROADMAP.md): prioritized product plan for trust, evals, onboarding, and release readiness.

## Current Product Notes

code-cli is currently optimized for local CLI use. The API server is intended for local integrations and binds to `127.0.0.1` by default. Binding it to a public interface should be treated as an advanced deployment decision and protected by a trusted network boundary.

