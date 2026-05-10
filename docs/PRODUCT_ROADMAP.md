# code-cli Product Roadmap

This document turns the current product assessment into an execution plan.
code-cli is already a serious Rust-native coding agent: the foundation is strong,
but the next work should favor trust, repeatability, and user clarity over adding
more isolated features.

## Current Score

| Area | Score | Read |
| --- | ---: | --- |
| Technical foundation | 8.7/10 | Strong workspace architecture, provider abstraction, tool registry, TUI, API server, hooks, MCP, and sessions. |
| Coding-agent UX | 8.2/10 | Powerful, but still has too many execution models for a new user to understand quickly. |
| Agent execution UX | 8.9/10 | Swarm/consensus permission, cancellation, retry, and detail visibility are now mostly solid. |
| Product readiness | 8.2/10 | Good enough for advanced users; needs stronger evaluation, onboarding, and documentation to feel product-grade. |

## Product Direction

code-cli should position itself as:

> A local-first, Rust-native coding agent for developers who want a fast,
> inspectable, multi-provider AI pair programmer with strong safety controls.

The core promise is not "many features." The promise is:

- The user can see what the agent is doing.
- The user can stop or recover from bad execution.
- The user can trust file edits and command execution.
- The user can use Anthropic, OpenAI, Gemini, local/custom OpenAI-compatible APIs, CLI agents, or custom APIs without changing workflow.
- Maintainers can verify regressions with tests and benchmarks.

## Priority Order

### P0 - Trust And Regression Safety

Do this first. A coding agent that cannot prove it still works after changes will become risky fast.

#### 1. Add Product Evals

Build a small repeatable evaluation suite for real coding-agent behavior.

Scope:
- Add 10 to 20 fixture tasks under `evals/` or `crates/code-cli-core/tests/fixtures/agent_tasks/`.
- Cover read-only analysis, single-file edit, multi-file edit, command execution, permission denial, failed command recovery, and agent delegation.
- Run against a deterministic fake provider where possible.
- For provider-dependent evals, allow opt-in real-provider runs behind an environment variable.

Done when:
- `cargo test --workspace` covers deterministic coding-agent flows.
- At least one eval proves a failed tool result is surfaced and the agent can recover.
- At least one eval proves permission denial does not silently mutate files.
- CI can run the deterministic evals without API keys.

Why:
Rust compile tests prove code shape. They do not prove the product behavior users care about.

#### 2. Add TUI Golden Snapshots

The TUI is now a major product surface. It needs snapshot protection.

Scope:
- Create stable fixtures for rendering the main conversation and Activity side panel.
- Snapshot these states:
  - idle welcome
  - streaming response
  - active tool
  - permission prompt
  - failed tool
  - swarm running
  - swarm failed with retry
  - completed response metrics
- Keep snapshots terminal-width specific, for example 100x32 and 140x40.

Done when:
- A visual regression in Activity, permission, streaming, or swarm UI fails a test.
- Snapshot fixtures do not require network or real providers.

Why:
The product is terminal UI heavy. Without golden snapshots, small layout regressions are too easy to miss.

#### 3. Make Recovery Paths First-Class

Users need clear ways out when the agent goes wrong.

Scope:
- Standardize recovery commands and hints:
  - `/retry-subagents`
  - `/undo`
  - `/undo-turn`
  - `/changes`
  - `/checkpoints`
  - Ctrl+C cancel behavior
- Add one Activity "Needs Attention" model for all failures:
  - failed command
  - failed edit
  - denied permission
  - cancelled background task
  - failed sub-agent
- Ensure every failure row answers:
  - what failed
  - why it failed
  - what the user can do next

Done when:
- Every failed tool/agent state has an actionable next step in the TUI.
- At least one test covers each recovery hint.

Why:
Coding agents fail. Product quality is mostly determined by how clearly they fail and recover.

### P1 - Product Simplicity And Onboarding

Do this after P0. The product is powerful, but the user should not need to understand internals.

#### 4. Define One Execution Model

Today the product exposes normal turns, direct `Agent`, `/swarm`, `/plan`, `/debug`, managed CLI providers, hooks, and cron. Those are useful, but they need one mental model.

Recommended model:

```text
Turn
  -> model thinks
  -> tools run
  -> optional delegated agents run
  -> files/commands/checks are summarized
  -> user can inspect, approve, retry, undo, or continue
```

Scope:
- Update user-facing docs and TUI copy to use the same terms:
  - "turn"
  - "tool"
  - "sub-agent"
  - "background task"
  - "permission"
  - "checkpoint"
- Avoid mixing "swarm", "agent", "consensus", and "background" without explaining their relationship.
- Add a short `docs/MENTAL_MODEL.md` or fold it into `docs/USAGE.md`.

Done when:
- A new user can understand when to use normal chat, `/plan`, `/debug`, `/swarm`, and `/subagent` from one page.
- TUI labels match the docs.

Why:
More features only help when the user can predict what will happen.

#### 5. Improve First-Run Experience

First-run should guide the user to a safe, successful first coding task.

Scope:
- Add or improve `/init` output so it explains:
  - selected provider/model
  - permission mode
  - current project root
  - recommended first command
- Add a small "safe first task" path:
  - ask for a repo summary
  - run read-only analysis
  - show Activity and file context
- Make missing API key/provider errors point to the next command, not just the error.

Done when:
- A fresh user can install, configure one provider, run one read-only repo analysis, and understand the result without reading multiple docs.

Why:
The product is currently easier for maintainers than for new users.

#### 6. Documentation Pass

Bring docs in line with actual behavior.

Scope:
- Update:
  - `docs/USAGE.md`
  - `docs/API.md`
  - `docs/RUNTIME_MODES.md`
  - `docs/TOOLS.md`
  - `docs/SKILLS.md`
- Document SSE/WebSocket event payloads:
  - `text`
  - `tool_start`
  - `tool_result`
  - `usage`
  - `done.metrics`
  - `rate_limit`
  - errors
- Add examples for:
  - TUI usage
  - `--print`
  - `serve`
  - permission modes
  - sub-agents

Done when:
- External API clients can implement a streaming client from the docs alone.
- User docs describe the current TUI behavior, not old behavior.

Why:
Undocumented product surfaces create support burden and slow adoption.

### P2 - Product Depth

Do this after trust and onboarding. These are important, but they should not outrank evals and UX consistency.

#### 7. Agent Detail Drilldown

Direct `Agent` and swarm should have a richer inspection view.

Scope:
- Show per-agent nested tool timeline.
- Let the user open a specific sub-agent output from Activity.
- Keep direct `Agent` output inspectable without flooding the parent response.

Done when:
- A failed direct `Agent` run can be debugged from Activity without searching raw transcript text.

Why:
Delegation only builds trust if nested work is inspectable.

#### 8. Provider Quality Matrix

Different providers have different streaming, tool, usage, and rate-limit behavior.

Scope:
- Create a documented provider capability matrix:
  - streaming
  - tool calling
  - token usage reporting
  - rate-limit metadata
  - image support
  - managed CLI mode
  - local/offline support
- Surface degraded capability in status UI where it matters.

Done when:
- Users can understand why one provider has exact tokens/sec and another has approximate metrics.
- Provider-specific limitations are explicit.

Why:
Multi-provider support is a strength only when differences are clear.

#### 9. Release Engineering

The product should be easy to ship and verify.

Scope:
- Add release checklist:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `cargo build --release`
  - smoke run for TUI, `--print`, and `serve`
- Add changelog discipline.
- Add binary size and startup-time tracking.

Done when:
- A maintainer can cut a release from one checklist without guessing.

Why:
Single-binary products need predictable release hygiene.

## Recommended Next 5 Sessions

### Session 1 - Deterministic Agent Evals

Goal:
- Add the first deterministic product eval suite.

Deliverables:
- 5 deterministic evals.
- Fake provider fixtures.
- Tests for permission denial, failed tool result, and simple edit flow.

Exit criteria:
- `cargo test --workspace` passes.
- Evals run without API keys.

### Session 2 - TUI Golden Snapshot Harness

Goal:
- Protect the most important terminal states.

Deliverables:
- Fixture App builder.
- Snapshot tests for Activity, permission prompt, streaming, and failed swarm.

Exit criteria:
- A changed Activity row breaks a snapshot test.

### Session 3 - Recovery UX Standardization

Goal:
- Make every failure actionable.

Deliverables:
- Unified "Needs Attention" copy.
- Recovery hints for failed tools, permissions, background cancellation, and sub-agent failures.
- Tests for failure detail rendering.

Exit criteria:
- Every common failure has an obvious next action.

### Session 4 - User Mental Model Docs

Goal:
- Make the product understandable.

Deliverables:
- `docs/MENTAL_MODEL.md` or expanded `docs/USAGE.md`.
- Updated command descriptions for normal turn, `/plan`, `/debug`, `/swarm`, `/subagent`.

Exit criteria:
- A new user can choose the right mode from docs alone.

### Session 5 - API Streaming Documentation

Goal:
- Make server mode usable by external clients.

Deliverables:
- SSE/WebSocket payload docs.
- Minimal client examples.
- Tests checked against documented payload shape.

Exit criteria:
- An external client can stream a turn and read metrics without reading source code.

## What Not To Do Next

Avoid these until P0 is complete:

- Do not add another provider unless it exposes a product-critical user segment.
- Do not add more slash commands before cleaning up the mental model.
- Do not deepen swarm behavior until deterministic evals cover existing agent flows.
- Do not polish visual details before golden snapshots exist.
- Do not add complex autonomy loops without stronger recovery and undo guarantees.

## North-Star Metrics

Track these over time:

- First successful task completion rate.
- Failed tool recovery rate.
- User-visible permission prompt clarity.
- Time from request to first visible response.
- Number of actions needed to inspect a failed tool/agent.
- Deterministic eval pass rate.
- Snapshot coverage for major TUI states.
- Release checklist pass rate.

## Target Score After This Roadmap

If P0 and P1 are completed well:

| Area | Target |
| --- | ---: |
| Technical foundation | 9.0/10 |
| Coding-agent UX | 9.0/10 |
| Agent execution UX | 9.3/10 |
| Product readiness | 9.0/10 |
| Overall | 9.0/10 |

The key is discipline: prove behavior first, simplify the mental model second,
then expand features.
