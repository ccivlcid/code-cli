# code-cli Work Log

---

## [2026-05-06] Session #113 - Context Status And Prompt Newline

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected `docs/image.png` and traced status-bar context calculation.

### Scope
- Explain what the status-bar `ctx` segment represents and whether it is operational.
- Make `Shift+Enter` insert a newline in the prompt input reliably across modifier combinations.
- Preserve pre-existing modified/untracked files.

### Findings
- [x] `ctx` in `docs/image.png` is the bottom status-bar context occupancy, not total token usage.
- [x] It is computed from current conversation messages, base system prompt, and available tool definitions divided by provider context window.
- [x] The value is intentionally different from `usage:* tok`; usage is cumulative/request-reported token consumption, while `ctx` is retained next-request context pressure.

### Completed
- [x] Added a shared `enter_inserts_newline` key helper that treats `Shift+Enter` as newline even when terminals attach additional modifier bits.
- [x] Applied the helper to normal, streaming, and vim-normal prompt handlers.
- [x] Added focused tests for shifted/plain Enter behavior.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui enter_inserts_newline -- --nocapture`
- [x] `cargo test -p code-cli-tui plain_enter_does_not_insert_newline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Context status analysis and prompt newline behavior completed.
- [x] Release build confirmed.
- [x] Dirty worktree still contains substantial pre-existing ongoing work; unrelated changes were preserved.

---

## [2026-05-06] Session #112 - Workspace Activity File And Verify Visibility

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Make Activity tab surface recent file and verification activity.
- Make `VerifyOutcome` populate Checks state, not only generic Activity info/error.
- Fix Activity timeline scrolling/hit-testing so recent details are not capped to a hidden 8-row slice.
- Preserve pre-existing modified/untracked files.

### Completed
- [x] Added Activity-tab recent Files and Checks sections using the same row widgets as the dedicated tabs.
- [x] Replaced the grouped/8-row Activity timeline slice with a full scrollable execution timeline.
- [x] Routed `VerifyOutcome` into `WorkspaceState.checks` and the Activity timeline with success/error status.
- [x] Added worktree fingerprint detection so external CLI/Bash file changes can surface as file activity and trigger auto-verify.
- [x] Exposed `worktree_changed` events through TUI, SSE, and WebSocket surfaces.
- [x] Added workspace tests for verify outcomes, external worktree changes, and full Activity timeline scroll capacity.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core submit_surfaces_verify_outcome_after_file_mutation -- --nocapture`
- [x] `cargo test -p code-cli-tui workspace -- --nocapture`
- [x] `cargo test -p code-cli-tui side_panel -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Workspace Activity/Files/Checks visibility fix completed.
- [x] Release build confirmed.
- [x] Dirty worktree still contains substantial pre-existing ongoing work; unrelated changes were preserved.

---

## [2026-05-06] Session #111 - Product Hardening Batch

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Execute assessment follow-ups 1, 3, 4, 5, and 6.
- Exclude first-run/install/onboarding follow-up 2 by user request.
- Preserve pre-existing modified/untracked files.

### Completed
- [x] Added a dirty-worktree release gate to `scripts/quality-check.ps1`, with `-SkipDirtyCheck` reserved for local iteration.
- [x] Documented the release dirty-worktree rule in `docs/RELEASE_CHECKLIST.md`.
- [x] Expanded deterministic product evals to 7 cases, covering read-only analysis, single-file write, multi-file write, permission denial, plan-mode blocking, failed tool recovery, and failed command recovery.
- [x] Strengthened managed CLI runtime wording so CLI mode is described as a coarse boundary, not a full code-cli-native sandbox.
- [x] Rewrote `docs/PROVIDERS.md` and `docs/MENTAL_MODEL.md` to remove mojibake and clarify provider/runtime ownership.
- [x] Cleaned mojibake in docs and touched source comments/user-visible text.
- [x] Split install logic out of `src/main.rs` into `src/install.rs`; `src/main.rs` is now below the 500-line project threshold.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core product_eval -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli_prompt_separates_external_cli_from_code_cli_native_tools -- --nocapture`
- [x] `cargo check --workspace`
- [x] `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\quality-check.ps1 -SkipRelease -SkipDirtyCheck`
- [x] `cargo build --release`

### Session End
- [x] Product hardening batch completed.
- [x] Release build confirmed.
- [x] Dirty worktree still contains pre-existing ongoing work; normal release gate now intentionally fails until those changes are committed/stashed/removed.

---

## [2026-05-06] Session #110 - Coding Agent Product Assessment

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before assessment.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Evaluate code-cli coldly as a coding-agent product.
- Use local implementation, docs, TODOs, and build status as evidence.
- Do not change product code.

### Notes
- Current worktree has many pre-existing modified/untracked files; assessment preserves them.

### Findings
- [x] Overall coding-agent product score assessed at 7.4/10.
- [x] Strong foundations: Rust-native architecture, shared engine across TUI/print/server, native tool registry, permission model, MCP/LSP/GraphQuery, sessions, hooks, edit recovery, verify outcomes, and release checklist.
- [x] Main gaps: product polish, install/onboarding, deterministic agent eval depth, dirty release hygiene, large modules, CLI-runtime safety boundary, and clearer proof that GraphQuery/LSP materially improves real agent outcomes.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Coding-agent product assessment completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #109 - Session Startup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree; existing uncommitted changes are present and will be preserved.

### Notes
- User greeted the agent; no feature/change request has been made yet.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Session startup completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #97 - Rolling CLI Token Usage Windows

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Show recent observed token usage windows for Codex/Gemini CLI users.
- Keep exact provider quota/rate-limit display separate from local observed token accounting.

### Completed
- [x] Added a TUI token-usage ledger at `~/.code-cli/token-usage.jsonl`.
- [x] Persisted per-turn observed `TokenUsage` totals by provider/mode/model.
- [x] Added rolling 5-hour and 7-day token totals to the status bar token segment.
- [x] Added focused unit coverage for rolling-window aggregation and status rendering.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui usage_windows -- --nocapture`
- [x] `cargo test -p code-cli-tui token_usage_segment_includes_rolling_windows_when_available -- --nocapture`
- [x] `cargo test -p code-cli-tui usage_summary -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Rolling token usage windows completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #96 - Token Usage Visibility

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree.

### Notes
- Current worktree already contains multiple uncommitted changes; this session will preserve unrelated user work.

### Scope
- Make token usage visible in the TUI instead of hiding it behind the ambiguous `T:` status segment.
- Add per-turn usage breakdown to completed response notices so Codex/Gemini CLI usage is easier to verify from the UI.

### Completed
- [x] Changed the bottom status bar token segment from `T:<rounded_k>` to explicit `usage:<formatted_total>`.
- [x] Added per-turn usage summaries to response metrics, completion notices, and `Responded` system messages.
- [x] Added focused unit coverage for token total formatting and usage breakdown rendering.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui format_token_total_labels_units -- --nocapture`
- [x] `cargo test -p code-cli-tui usage_summary -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Token usage visibility fix completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #95 - CLI Provider Token Usage

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Make token usage reporting more reliable for Codex CLI and Gemini CLI.
- Add parser coverage for current and fallback usage payload shapes.
- Keep changes scoped to managed CLI provider parsing/runtime behavior.

### Completed
- [x] Changed Gemini CLI headless prompt flag from empty `-p ""` to inert `-p " "` so Gemini 0.41 Windows shims keep non-interactive stream-json mode.
- [x] Broadened managed CLI usage parsing to support `usage`, `stats`, OpenAI-style `prompt_tokens`/`completion_tokens`, Gemini `cached`, and Codex `token_count` payloads.
- [x] Added Codex coverage for `turn.completed.usage` and `event_msg.payload.info.last_token_usage`.
- [x] Added `CODE_CLI_CLI_JSON_LOG` support to append raw managed-CLI JSONL lines for diagnosing provider output shape changes.
- [x] Made empty CLI stdout surface as an error event instead of silently completing with no response or token usage.

### Verification
- [x] `cargo test -p code-cli-provider cli::tests::codex_parser_emits_usage -- --nocapture`
- [x] `cargo test -p code-cli-provider cli::tests::gemini_args_include_prompt_flag_to_force_non_interactive_mode -- --nocapture`
- [x] `cargo test -p code-cli-provider cli::tests::gemini_parser_emits_usage_and_stop_on_result_event -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-provider -- --nocapture`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] CLI provider token usage improvements completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #94 - Product Quality Foundations

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree with repository-local `safe.directory` override.

### Scope
- Start implementing the four competitive-quality foundations:
  deterministic product evals, TUI golden snapshots, release checklist, and
  first-run onboarding.
- Keep changes incremental and testable.

### Completed
- [x] Added an end-to-end deterministic submit eval that verifies file mutation plus the new verification outcome event path.
- [x] Exposed verification command outcomes through core `TurnEvent`, TUI stream handling, SSE, and WebSocket payloads.
- [x] Added a TUI golden snapshot for permission-block attention state in the side panel.
- [x] Added `/init guide` as a first-run onboarding/doctor command, with safe starter task guidance and key recovery commands.
- [x] Documented `/init guide` in `docs/USAGE.md`.
- [x] Added `docs/RELEASE_CHECKLIST.md` and linked it from `docs/INDEX.md`.
- [x] Fixed the Windows release gate by using rustfmt `newline_style = "Auto"` and making `scripts/quality-check.ps1` fail on nonzero native command exits.
- [x] Hardened Windows Bash selection so broken Git Bash is skipped and command tests fall back cleanly.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core product_eval -- --nocapture`
- [x] `cargo test -p code-cli-core submit_surfaces_verify_outcome_after_file_mutation -- --nocapture`
- [x] `cargo test -p code-cli-tui response_metric_snapshot_tests -- --nocapture`
- [x] `cargo test -p code-cli-tui golden_needs_attention_permission_block -- --nocapture`
- [x] `cargo test -p code-cli-tui help_mentions_first_run_guide -- --nocapture`
- [x] `cargo test -p code-cli-server websocket_submit_streams_text_and_done -- --nocapture`
- [x] `cargo test -p code-cli-tools bash::runner::tests -- --nocapture`
- [x] `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Session End
- [x] Product quality foundation implementation completed.
- [x] Release build confirmed.

---

## [2026-05-06] Session #93 - Competitive Product Quality Assessment

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before assessment.
- [ ] Checked dirty worktree before assessment. Blocked by Git dubious ownership safe-directory protection.

### Scope
- Assess code-cli's current coding-agent product quality against current competitors.
- Use local implementation/documentation plus current public competitor references.
- Keep work analysis-focused; do not change product code.

### Findings
- [x] Current local foundation is strong: Rust-native workspace, TUI, local API, native tool registry, MCP, hooks, sessions, GraphQuery, verification outcomes, usage/rate-limit telemetry, and turn-level undo/checkpoints.
- [x] Competitive gap is mainly productization: first-run/onboarding, IDE/cloud workflow depth, deterministic product evals, broader TUI golden snapshots, release checklist discipline, and provider capability clarity.
- [x] Overall competitive product quality assessed at roughly 7.9/10 today.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Competitive product quality assessment completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #92 - Product Roadmap Documentation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Turn the coding-agent product assessment into an actionable roadmap.
- Document what should be done first, why, and how to know each item is finished.
- Keep changes limited to documentation and work log updates.

### Completed
- [x] Added `docs/PRODUCT_ROADMAP.md` with current product scores, product direction, P0/P1/P2 priorities, concrete done criteria, and a five-session execution plan.
- [x] Prioritized trust and regression safety first: deterministic product evals, TUI golden snapshots, and recovery UX standardization.
- [x] Added the roadmap to `docs/INDEX.md` so maintainers can find it.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Product roadmap documentation completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #91 - Agent Execution UI/UX Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Audit the project for agent execution UI/UX issues.
- Score the current agent execution experience and identify the highest-impact improvements.
- Avoid broad code changes; keep this session analysis-focused unless a critical defect requires a fix.

### Initial Notes
- Current worktree already contains many modified files; this session will not revert or normalize unrelated changes.
- Latest open TODOs include documenting SSE/WebSocket metrics payloads and considering broader terminal-buffer golden snapshots.

### Findings
- [x] Generic `/swarm` has a good preview/edit step and clear Activity rollup.
- [x] Activity panel exposes sub-agent progress, pending permission context, and click/Alt+R retry affordance.
- [x] `/plan` and `/debug` use read-only consensus agents before synthesis, which is a sound safety model.
- [x] Direct `Agent` tool progress is collapsed into a single pseudo-agent and nested tool result states are not represented precisely.
- [x] Generic `/swarm` runs without a permission prompt channel, so Default-mode write/shell tasks can fail with "Permission required" instead of asking inline.
- [x] Background swarm/consensus work lacks a real user-visible cancel/abort control; normal Ctrl+C only shows the exit hint outside streaming mode.
- [x] Failed direct `Agent` tool runs can show a retry affordance, but retry intentionally excludes `agent-tool`, producing a dead-end action.
- [x] Swarm Activity detail only shows the latest four agent rows, so older failed task details can be hidden behind a rollup.

### Score
- Generic `/swarm` execution UX: 8.4/10.
- Direct `Agent` tool execution UX: 7.4/10.
- `/plan` and `/debug` consensus agent UX: 8.6/10.
- Permission and recovery UX: 7.2/10.
- Overall agent execution UI/UX: 8.0/10.

### Completed
- [x] Routed `/swarm`, `/subagent`, `/plan`, and `/debug` background agents through the TUI permission channel so Default-mode Bash/Edit/Write requests can prompt inline instead of failing as "Permission required".
- [x] Added a shared background cancellation flag and Ctrl+C cancellation path for swarm/consensus work.
- [x] Preserved cancellation through core swarm agents by passing the shared cancel flag into each sub-agent turn loop.
- [x] Removed the dead retry affordance for failed direct `Agent` tool runs; retry remains available only for retryable generic swarm tasks.
- [x] Rendered all failed swarm rows plus the latest non-failed rows in the Activity card so old failures do not disappear behind the rollup.
- [x] Mapped direct `Agent` nested tool progress to real started/completed/failed statuses instead of treating all nested tool results as running.
- [x] Added regression coverage for direct `Agent` tool success/failure progress mapping.

### Score Update
- Generic `/swarm` execution UX: 8.4/10 -> 9.1/10.
- Direct `Agent` tool execution UX: 7.4/10 -> 8.2/10.
- `/plan` and `/debug` consensus agent UX: 8.6/10 -> 9.0/10.
- Permission and recovery UX: 7.2/10 -> 8.8/10.
- Overall agent execution UI/UX: 8.0/10 -> 8.9/10.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui agent_tool -- --nocapture`
- [x] `cargo test -p code-cli-tui swarm -- --nocapture`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo test -p code-cli-core swarm -- --nocapture`
- [x] `cargo build --release`

### Notes
- Follow-up confirmed the clippy block was argument-count linting, not a compile/runtime failure.
- Refactored `handle_text_only_turn` parameters into `TextOnlyTurnContext`.
- Refactored the TUI background swarm runner parameters into `BackgroundSwarmTask`.
- `cargo clippy --workspace --all-targets -- -D warnings` now passes.

### Session End
- [x] Agent execution UI/UX audit and fixes completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #90 - Response UX Snapshot And Slow-Start Diagnostics

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Finish the remaining two high-impact LLM response UX items.
- Add snapshot-style TUI coverage for live throughput and completed response metric rows.
- Add slow/no-first-response diagnostics with provider/model and elapsed time.

### Completed
- [x] Added slow first-response diagnostics in the streaming tail after 5 seconds with provider/model and elapsed wait time.
- [x] Kept the generic waiting copy before the slow-start threshold so normal fast responses do not get noisy.
- [x] Added snapshot-style coverage for exact live throughput rendering and approximate fallback rendering.
- [x] Added snapshot-style coverage for the completed `Response` metric row in the Activity timeline.

### Score Update
- LLM response UI/UX: 9.4/10 -> 9.7/10.
- LLM response observability: 9.5/10 -> 9.7/10.
- Overall LLM response experience: 9.5/10 -> 9.7/10.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui waiting_response_detail -- --nocapture`
- [x] `cargo test -p code-cli-tui response_metric_timeline_row_snapshot -- --nocapture`
- [x] `cargo test -p code-cli-tui live_response_rate -- --nocapture`
- [x] `cargo test -p code-cli-tui render::streaming -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Document SSE/WebSocket `usage` and `done.metrics` payloads for external clients.
- [ ] Consider full terminal-buffer golden snapshots once the TUI test harness has a stable fixture App builder.

### Session End
- [x] Response snapshot coverage and slow-start diagnostics completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #89 - Live Usage-Based Response Rate

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 LLM response UX.
- Prefer provider-reported streaming usage for live tok/s when available, with the existing character estimate as fallback.

### Completed
- [x] Added `TurnEvent::UsageUpdated` and forwarded provider `StreamEvent::Usage` from the core stream loop.
- [x] Stored live usage snapshots in TUI runtime state for the active turn.
- [x] Updated live response rate rendering to prefer provider usage tokens and fall back to the previous `chars/4` estimate only when usage is unavailable.
- [x] Exposed streaming usage updates through SSE `usage` events and WebSocket `usage` messages.
- [x] Added regression coverage for exact vs approximate live response-rate formatting and API usage events.

### Score Update
- LLM response UI/UX: 9.2/10 -> 9.4/10.
- LLM response speed observability: 9.3/10 -> 9.5/10.
- Overall LLM response experience: 9.3/10 -> 9.5/10.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core collect_assistant_turn_forwards_stream_events -- --nocapture`
- [x] `cargo test -p code-cli-tui live_response_rate -- --nocapture`
- [x] `cargo test -p code-cli-server websocket_submit_streams_text_and_done -- --nocapture`
- [x] `cargo test -p code-cli-server documented_session_routes_stream_and_report_in_memory_session -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Add end-to-end terminal snapshot coverage for the live throughput indicator and completed response metric row.
- [ ] Add slow/no-first-response diagnostics that show provider/model and elapsed time before the first stream event.
- [ ] Document SSE/WebSocket `usage` and `done.metrics` payloads for external clients.

### Session End
- [x] Live usage-based response rate completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #88 - LLM Response Metrics Activity History

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 LLM response UX.
- Persist completed response metrics in the Activity panel so they remain inspectable after the transient completion notice disappears.

### Completed
- [x] Added a `Response` success timeline event for completed LLM response metrics.
- [x] Wired turn completion to persist provider/model, total time, first-response latency, tokens/sec, and total turn tokens into Activity history.
- [x] Kept the existing Recent Work turn summary unchanged while making response diagnostics inspectable in the execution timeline.
- [x] Added regression coverage for response metric timeline recording.

### Score Update
- LLM response UI/UX: 8.9/10 -> 9.2/10.
- LLM response observability: 8.9/10 -> 9.3/10.
- Overall LLM response experience: 9.0/10 -> 9.3/10.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui records_response_metrics_as_success_timeline_event -- --nocapture`
- [x] `cargo test -p code-cli-tui activity_timeline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Use provider-reported token deltas, if available, for live exact tok/s instead of approximate chars/4 while streaming.
- [ ] Add end-to-end terminal snapshot coverage for the live throughput indicator and completed response metric row.
- [ ] Add slow/no-first-response diagnostics that show provider/model and elapsed time before the first stream event.

### Session End
- [x] Response metrics Activity history completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #87 - LLM Response Metrics UX

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Implement the remaining LLM response observability and UI/UX issues from Session #86.
- Add first-response latency, total response time, output throughput, and provider/model labels to completion metrics.
- Surface compact live streaming throughput in the TUI and expose metrics to API clients.

### Completed
- [x] Added `ResponseMetrics` to `TurnComplete` with provider, model, total response time, first visible response latency, and output tokens/sec.
- [x] Tracked first visible response from text deltas and tool-start responses across the core turn loop.
- [x] Added compact live streaming throughput in the TUI tail using elapsed time and approximate token rate.
- [x] Added completion summaries in the TUI with provider/model, total time, first-response latency, and final tokens/sec.
- [x] Exposed `usage` and `metrics` on SSE and WebSocket `done` events.
- [x] Added deterministic metric-calculation regression coverage and API event assertions.

### Score Update
- LLM response functionality: 8.7/10 -> 9.1/10.
- LLM response UI/UX: 8.3/10 -> 8.9/10.
- LLM response local rendering/event speed: 8.8/10 -> 8.9/10.
- LLM response observability: 6.5/10 -> 8.9/10.
- Overall LLM response experience: 8.4/10 -> 9.0/10.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core response_metrics -- --nocapture`
- [x] `cargo test -p code-cli-core collect_assistant_turn -- --nocapture`
- [x] `cargo test -p code-cli-server websocket_submit_streams_text_and_done -- --nocapture`
- [x] `cargo test -p code-cli-server documented_session_routes_stream_and_report_in_memory_session -- --nocapture`
- [x] `cargo test -p code-cli-tui streaming -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Use provider-reported token deltas, if available, for live exact tok/s instead of approximate chars/4 while streaming.
- [ ] Add a compact response metrics row to the Activity panel history so old turns are inspectable after the transient notice disappears.
- [ ] Add end-to-end terminal snapshot coverage for the live throughput indicator.

### Session End
- [x] LLM response metrics UX completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #86 - LLM Response UX and Speed Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Analyze LLM response functionality, TUI/API UX, and local response rendering speed.
- Score the current implementation and identify the highest-impact improvements.
- Avoid broad code changes unless a critical issue appears during analysis.

### Findings
- [x] Streaming pipeline is end-to-end: provider SSE/CLI events -> `TurnEvent::TextDelta` -> TUI `current_response` -> incremental streaming renderer.
- [x] TUI has useful first-response waiting state, live cursor, live tool summary, thinking state hint, token/cost accounting, rate-limit display, and completion notice.
- [x] Rendering performance is already optimized with message cache, streaming stable-prefix rendering, per-line height cache, and dirty redraw gating.
- [x] API server exposes text/tool/done/rate-limit events over SSE and WebSocket.
- [x] Main missing product metric is explicit first-token latency and tokens/sec instrumentation in the UI/server events.
- [x] Completion summary only appears after 2 seconds and does not show first-token time or generation speed.
- [x] Long LLM answers are locally efficient, but streaming markdown is intentionally lightweight and less faithful than final markdown rendering.

### Score
- LLM response functionality: 8.7/10.
- LLM response UI/UX: 8.3/10.
- LLM response local rendering/event speed: 8.8/10.
- LLM response observability: 6.5/10.
- Overall LLM response experience: 8.4/10.

### Speed Check
- `cargo check --workspace`: 8.90s.
- Warm `cargo test -p code-cli-tui streaming -- --nocapture`: 1.47s.
- Warm `cargo test -p code-cli-tui render::messages -- --nocapture`: 1.84s.
- Warm `cargo test -p code-cli-provider streaming -- --nocapture`: 1.14s.
- Warm `cargo test -p code-cli-server stream -- --nocapture`: 1.46s.
- `cargo build --release`: 4.75s.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Add first-token latency, total generation time, output token/sec, and provider/model labels to turn completion metrics.
- [ ] Surface a compact live throughput indicator while streaming.
- [ ] Emit timing metrics through SSE/WebSocket `done` events for API clients.
- [ ] Add regression tests for timing metric calculation independent of wall-clock provider latency.

### Session End
- [x] LLM response UX and speed analysis completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #85 - Sub-agent Retry Activation UX

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Add direct keyboard/mouse retry activation from the Activity card.
- Keep the existing `/retry-subagents` command path stable.

### Completed
- [x] Added an Activity retry hit target for failed sub-agent runs.
- [x] Clicking the failed sub-agent retry hint now invokes the same retry path as `/retry-subagents`.
- [x] Added `Alt+R` keyboard retry activation and focuses the Activity tab before retrying.
- [x] Updated the Activity hint from command-only text to `click or Alt+R`.
- [x] Reused the existing failed-task extraction and retry command logic to avoid divergent retry behavior.
- [x] Added regression coverage for Activity body hit-testing with side-panel scroll offsets.

### UX Score Update
- Overall sub-agent UX: 9.5/10 -> 9.7/10.
- Generic `/swarm` UX: 8.8/10 -> 9.2/10.
- Direct `Agent` tool UX: unchanged at 8.2/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/swarm.rs
crates/code-cli-tui/src/event/keys/shared.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/mod.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui activity_body_line_accounts_for_panel_scroll -- --nocapture`
- [x] `cargo test -p code-cli-tui failed_swarm_tasks_excludes_completed_and_direct_agent_tool -- --nocapture`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Consider applying the same preview/edit affordance to `/plan` and `/debug` consensus prompts if users commonly paste multi-step requests there.
- [ ] Consider a richer direct `Agent` detail drilldown so nested tool output is easier to inspect without opening raw tool output.
- [ ] Consider a visual selected/focus state for Activity action rows if more actions are added.

### Session End
- [x] Activity retry activation completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #84 - Sub-agent Permission Activity Context

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Make pending permission prompts easier to understand from the Activity/workspace panel.
- Keep existing permission overlay behavior stable.

### Completed
- [x] Added pending permission visibility to the Activity tab's Current Work block.
- [x] Added a Needs Attention permission block with the requested tool, target summary, and keyboard choices.
- [x] Summarize structured Edit/Write permission payloads as file actions (`edit`, `write`, `overwrite`) instead of opaque prompt text.
- [x] Fall back to the first non-empty permission summary line for Bash/other tool requests.
- [x] Added localized side-panel labels and regression tests for permission summary helpers.

### UX Score Update
- Overall sub-agent UX: 9.3/10 -> 9.5/10.
- Direct `Agent` tool UX: 7.8/10 -> 8.2/10.
- Generic `/swarm` UX: unchanged at 8.8/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui permission_payload_target_summarizes_file_actions -- --nocapture`
- [x] `cargo test -p code-cli-tui first_non_empty_line_skips_blank_permission_summaries -- --nocapture`
- [x] `cargo test -p code-cli-tui records_permission_timeline_events -- --nocapture`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Add mouse/keyboard activation for retry from the Activity card instead of command-only retry.
- [ ] Consider applying the same preview/edit affordance to `/plan` and `/debug` consensus prompts if users commonly paste multi-step requests there.
- [ ] Consider a richer direct `Agent` detail drilldown so nested tool output is easier to inspect without opening raw tool output.

### Session End
- [x] Permission Activity context completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #83 - Swarm Task Preview/Edit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Add a preview/edit step for generic `/swarm` task parsing.
- Keep `/subagent`, `/plan`, and `/debug` execution paths stable.

### Completed
- [x] Changed `/swarm` into a preview-first command.
- [x] Added `/swarm-run` as the explicit execution command after review/edit.
- [x] Pre-fills the input box with the canonical `/swarm-run task1; task2` command so users can edit parsed tasks before launching sub-agents.
- [x] Improved task parsing for semicolon lists and pasted Markdown-style multiline lists.
- [x] Kept `/subagent` and `/retry-subagents` as immediate execution commands.
- [x] Added localized preview/run command strings and parser regression tests.

### UX Score Update
- Overall sub-agent UX: 9.0/10 -> 9.3/10.
- Generic `/swarm` UX: 8.2/10 -> 8.8/10.
- Direct `Agent` tool UX: unchanged at 7.8/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/mod_tests.rs
crates/code-cli-tui/src/commands/swarm.rs
crates/code-cli-tui/src/i18n.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui swarm -- --nocapture`
- [x] `cargo test -p code-cli-tui command_requires_input_only_for_unsafe_empty_dispatch -- --nocapture`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Add richer sub-agent permission context in the Activity card when permission prompts are pending.
- [ ] Add mouse/keyboard activation for retry from the Activity card instead of command-only retry.
- [ ] Consider applying the same preview/edit affordance to `/plan` and `/debug` consensus prompts if users commonly paste multi-step requests there.

### Session End
- [x] Swarm preview/edit flow completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #82 - Sub-agent Retry Controls

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Add a practical retry control for failed generic `/swarm` and `/subagent` tasks.
- Make failure detail remain visible long enough to act on it.

### Completed
- [x] Added `/retry-subagents` command.
- [x] Re-runs only failed generic swarm tasks from the current sub-agent status card.
- [x] Excludes direct `AgentTool` failures from retry because those are model-internal delegations without a reliable original user task.
- [x] Kept failed sub-agent cards visible instead of expiring after 20 seconds.
- [x] Added Activity-card hints for retry command and error detail visibility.
- [x] Added localized command and status strings.
- [x] Added regression test for failed-task extraction.

### UX Score Update
- Overall sub-agent UX: 8.7/10 -> 9.0/10.
- Generic `/swarm` UX: 7.6/10 -> 8.2/10.
- Direct `Agent` tool UX: unchanged at 7.8/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tui/src/app/turn.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/swarm.rs
crates/code-cli-tui/src/i18n.rs
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui failed_swarm_tasks_excludes_completed_and_direct_agent_tool`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Improve `/swarm` task parsing with preview/edit before execution.
- [ ] Add richer sub-agent permission context in the Activity card when permission prompts are pending.
- [ ] Add mouse/keyboard activation for retry from the Activity card instead of command-only retry.

### Session End
- [x] Sub-agent retry command completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #81 - Sub-agent Permission Relay

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Propagate interactive permission prompts from direct `AgentTool` sub-agents.
- Preserve top-level permission UI behavior and keep non-interactive callers safe.

### Completed
- [x] Added runtime-only `ToolContext.permission_tx` so nested tool runtimes can forward permission prompts to the parent UI.
- [x] Wired orchestration to pass the active permission channel into each tool call context.
- [x] Changed direct `AgentTool` sub-agent turns from `permission_tx: None` to the parent permission channel.
- [x] Labeled sub-agent permission prompts as `Allow sub-agent to execute ...?` and prefixed summaries with `Sub-agent request:`.
- [x] Kept non-interactive/no-channel behavior unchanged: permission-required tools still fail safely with the existing error.
- [x] Added regression tests for sub-agent permission labeling and direct `AgentTool` permission relay.

### UX Score Update
- Overall sub-agent UX: 8.3/10 -> 8.7/10.
- Direct `Agent` tool UX: 7.0/10 -> 7.8/10.
- Generic `/swarm` UX: unchanged at 7.6/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tools/src/traits.rs
crates/code-cli-tools/src/orchestration.rs
crates/code-cli-tools/src/file_edit.rs
crates/code-cli-tools/src/file_read.rs
crates/code-cli-tools/src/file_write.rs
crates/code-cli-tools/src/glob.rs
crates/code-cli-tools/src/graph_query.rs
crates/code-cli-core/src/agent_tool.rs
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/engine/init.rs
crates/code-cli-core/src/cron.rs
crates/code-cli-core/src/swarm.rs
crates/code-cli-core/src/query/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core agent_tool`
- [x] `cargo test -p code-cli-tools sub_agent_permission_prompts_are_labeled`
- [x] `cargo clippy -p code-cli-tools -p code-cli-core -p code-cli-tui -p code-cli-server --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tools`
- [x] `cargo test -p code-cli-core`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo test -p code-cli-server`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Add retry/detail controls for failed sub-agent tasks.
- [ ] Improve `/swarm` task parsing with preview/edit before execution.
- [ ] Add richer sub-agent permission context in the Activity card when permission prompts are pending.

### Session End
- [x] Sub-agent permission relay completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #80 - Direct Agent Tool UX Relay

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue the ordered path toward 10/10 sub-agent UX.
- Improve the direct `Agent` tool path, currently the weakest sub-agent UX surface.
- Keep changes scoped so existing `/swarm`, `/plan`, and `/debug` behavior remains stable.

### Completed
- [x] Added a runtime-only `ToolContext.progress` bridge so tools can report nested live progress without depending on TUI types.
- [x] Added `TurnEvent::ToolProgress` and a parent turn-loop reporter that forwards tool progress to TUI/SSE/WS clients.
- [x] Changed direct `AgentTool` execution to drain sub-agent events while the sub-agent turn loop is running, not only after completion.
- [x] Relayed direct `AgentTool` start, inner tool start/result/error, completion, and failure messages.
- [x] Mapped direct `AgentTool` progress into the Activity-tab sub-agent progress card.
- [x] Kept final `AgentTool` result text compatible for the parent LLM context.

### UX Score Update
- Overall sub-agent UX: 7.8/10 -> 8.3/10.
- Direct `Agent` tool UX: 5.8/10 -> 7.0/10.
- Generic `/swarm` UX: unchanged at 7.6/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.

### Changed Files
```
crates/code-cli-tools/src/traits.rs
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/agent_tool.rs
crates/code-cli-core/src/engine/init.rs
crates/code-cli-core/src/cron.rs
crates/code-cli-core/src/swarm.rs
crates/code-cli-core/src/query/tests.rs
crates/code-cli-tools/src/file_edit.rs
crates/code-cli-tools/src/file_read.rs
crates/code-cli-tools/src/file_write.rs
crates/code-cli-tools/src/glob.rs
crates/code-cli-tools/src/graph_query.rs
crates/code-cli-tools/src/orchestration.rs
crates/code-cli-tui/src/stream.rs
crates/code-cli-tui/src/stream/tool_lifecycle.rs
crates/code-cli-server/src/sse.rs
crates/code-cli-server/src/ws.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core agent_tool`
- [x] `cargo test -p code-cli-tui agent_tool_progress`
- [x] `cargo clippy -p code-cli-core -p code-cli-tui -p code-cli-server --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-tools`
- [x] `cargo test -p code-cli-core`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo test -p code-cli-server`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Propagate interactive permission prompts from sub-agents instead of running direct `AgentTool` with `permission_tx: None`.
- [ ] Add retry/detail controls for failed sub-agent tasks.
- [ ] Improve `/swarm` task parsing with preview/edit before execution.

### Session End
- [x] Direct `AgentTool` progress relay completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #79 - Structured Swarm Progress

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Start the ordered path toward 10/10 sub-agent UX.
- Replace string-only swarm progress with structured events.
- Keep existing chat progress text compatible while enabling workspace/agent-card UI next.

### Completed
- [x] Added structured `SwarmProgressEvent` metadata for generic swarm/sub-agent progress.
- [x] Preserved the existing chat progress text through `display_message()` so old transcript behavior remains compatible.
- [x] Added TUI runtime state for active swarm agents, totals, completed count, failed count, and short-lived completion display.
- [x] Added an Activity-tab sub-agent progress card for generic `/swarm` and `/subagent` runs.
- [x] Kept `/plan` and `/debug` on their dedicated consensus stage UI to avoid duplicate workspace cards.
- [x] Added regression tests for structured progress formatting and workspace status mapping.

### UX Score Update
- Overall sub-agent UX: 7.1/10 -> 7.8/10.
- Generic `/swarm` UX: 6.5/10 -> 7.6/10.
- `/plan` and `/debug` consensus UX: unchanged at 8.4/10.
- Direct `Agent` tool UX: unchanged at 5.8/10.

### Changed Files
```
crates/code-cli-core/src/swarm.rs
crates/code-cli-tui/src/actions/pending.rs
crates/code-cli-tui/src/actions/polling.rs
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/app/turn.rs
crates/code-cli-tui/src/commands/verify.rs
crates/code-cli-tui/src/event/mod.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core swarm_progress`
- [x] `cargo test -p code-cli-tui swarm_progress`
- [x] `cargo test -p code-cli-tui swarm_rollup`
- [x] `cargo clippy -p code-cli-core -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-core`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Remaining Toward 10/10
- [ ] Relay direct `Agent` tool inner activity into workspace instead of hiding it inside one parent tool result.
- [ ] Propagate permission/blocking states for sub-agents so waiting/denied work is visible.
- [ ] Add retry/detail controls for failed sub-agent tasks.
- [ ] Improve `/swarm` task parsing with preview/edit before execution.

### Session End
- [x] Structured swarm progress implementation completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #78 - Sub-agent UX Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Analyze sub-agent UX across `/swarm`, `/plan`, `/debug`, and the agent tool path.
- Identify remaining UX problems after the recent plan/workspace improvements.
- Score current sub-agent UX and propose priority fixes.

### Findings
- [x] `/plan` and `/debug` have improved UX after recent stage-card/result-card work, but generic `/swarm` and `/subagent` still use raw progress strings.
- [x] Generic swarm progress is string-only (`[agent-n] Starting/Completed`) and lacks structured per-agent metadata for UI cards, cancellation, or detailed drilldown.
- [x] The direct `Agent` tool returns nested tool activity as plain text inside one parent tool result, so the workspace cannot show sub-agent progress live.
- [x] Sub-agent permission prompts are disabled (`permission_tx: None`), which can make blocking/denied work feel opaque.
- [x] `/swarm` task parsing is semicolon-only and has no preview/edit step, which is brittle for natural language tasks.
- [x] Error output lacks actionable remediation and retry controls.

### Score
- Overall sub-agent UX: 7.1/10.
- `/plan` and `/debug` consensus UX: 8.4/10.
- Generic `/swarm` UX: 6.5/10.
- Direct `Agent` tool UX: 5.8/10.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Analysis completed with score and prioritized fixes.

---

## [2026-05-05] Session #77 - Consensus Result Cards

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Improve the chat-history display for `/plan` and `/debug` consensus results.
- Make completed sub-agent outputs read like compact cards instead of plain bullets.
- Preserve raw sub-agent output inside the synthesis prompt so execution quality is unchanged.

### Completed
- [x] Changed consensus result display from plain bullet summaries to compact box-style cards.
- [x] Added card numbering (`1/N`, `2/N`, etc.) so perspective count and order are clear.
- [x] Replaced blank-line splitting with task-header splitting so multi-paragraph sub-agent output stays in the correct card.
- [x] Preserved raw `results` for the synthesis prompt; only chat-history display formatting changed.
- [x] Added regression tests for hidden raw prompts and robust task-header parsing.

### Changed Files
```
crates/code-cli-tui/src/actions/polling.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui consensus_display`
- [x] `cargo test -p code-cli-tui consensus_cards`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] `/plan` and `/debug` consensus results are easier to scan in chat history.
- [x] Release build succeeds.

---

## [2026-05-05] Session #76 - Workspace Pet Auto Hide

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Implement the next workspace UX fix.
- Auto-hide the side-panel pet when Activity content needs the vertical space.
- Preserve pet behavior for low-density tabs and collapsed workspace rail behavior.

### Completed
- [x] Added density-aware pet visibility for the side panel.
- [x] Activity tab now hides the pet when body content would overflow with the pet block reserved.
- [x] Non-Activity tabs keep the configured pet behavior unchanged.
- [x] Added regression tests for Activity overflow hiding and non-Activity preservation.

### Changed Files
```
crates/code-cli-tui/src/render/side_panel/mod.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui pet_auto`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] Workspace Activity gets more vertical room during dense `/plan` and tool-heavy turns.
- [x] Release build succeeds.

---

## [2026-05-05] Session #75 - Plan Workspace Stage Card

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Implement the next `/plan` workspace UX fix.
- Show plan/debug consensus progress as a dedicated stage card in the Activity tab instead of burying it in raw logs.
- Keep the existing Activity timeline grouping and recent-row click behavior intact.

### Completed
- [x] Added `ConsensusStatus` with explicit kind/stage/subject/agent counters for workspace rendering.
- [x] `/plan` and `/debug` now start a workspace-visible consensus stage state.
- [x] Swarm completion advances the card from stage 1 collection to stage 2 synthesis/execution.
- [x] Failed consensus runs now show a temporary failed stage instead of disappearing silently.
- [x] Successful synthesis turns mark the consensus card complete briefly before it expires.
- [x] Added a top Activity-tab stage card with Korean/English labels for plan/debug progress.
- [x] Added regression tests for consensus stage numbering and status mapping.

### Changed Files
```
crates/code-cli-tui/src/actions/polling.rs
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/app/turn.rs
crates/code-cli-tui/src/commands/approve.rs
crates/code-cli-tui/src/commands/session.rs
crates/code-cli-tui/src/event/keys/streaming.rs
crates/code-cli-tui/src/event/mod.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
crates/code-cli-tui/src/stream/disconnect.rs
crates/code-cli-tui/src/stream/turn_complete.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui consensus_stage`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] Workspace Activity now has an explicit plan/debug progress card.
- [x] `/plan` lifecycle is visible as stages 1/3, 2/3, and final done/failed state.
- [x] Release build succeeds.

---

## [2026-05-05] Session #74 - Workspace Activity Grouping

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Implement the next recommended plan/workspace UX fix.
- Group noisy repeated workspace Activity rows so plan execution is readable in the side panel.
- Preserve clickable activity detail behavior as much as possible for recent ungrouped rows.

### Completed
- [x] Grouped older Activity timeline rows by status and normalized label during side-panel rendering.
- [x] Kept the most recent 8 raw Activity rows visible and clickable for tool-output detail lookup.
- [x] Added `activity_timeline_len` so grouped summary rows cannot be misinterpreted as clickable raw timeline rows.
- [x] Added Korean/English labels for the grouped-history and recent-detail sections.
- [x] Added regression tests for repeated `tool_result` grouping, status boundaries, and recent-row splitting.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/side_panel/i18n.rs
crates/code-cli-tui/src/render/side_panel/mod.rs
crates/code-cli-tui/src/render/side_panel/tabs.rs
crates/code-cli-tui/src/workspace/mod.rs
crates/code-cli-tui/src/workspace/types.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui activity_timeline`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] Workspace Activity now summarizes older repeated tool/result noise before showing recent raw details.
- [x] Recent Activity rows remain clickable, while grouped summary rows are explicitly non-clickable.
- [x] Release build succeeds.

---

## [2026-05-05] Session #73 - Plan Progress Display Metadata

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Implement the first recommended `/plan` UX fix.
- Hide raw sub-agent prompts from plan progress/result display while preserving the full prompts sent to agents.
- Keep generic `/swarm` behavior compatible.

### Completed
- [x] Added optional task display names to `SwarmConfig`.
- [x] Updated `TaskList` so UI-facing progress/results use display names while agents still receive full task descriptions.
- [x] Wired `/plan` to label sub-agents as `Correctness and edge cases`, `Smallest viable implementation`, and `Risk and rollback`.
- [x] Changed `/plan` start copy to explicit `Plan stage 1/3: collecting plans`.
- [x] Changed consensus completion display to structured plan/debug cards instead of generic raw Swarm log/results.
- [x] Added a stage 2 message before synthesis/execution begins.
- [x] Added regression tests proving display labels hide raw prompts in swarm results and consensus display output.

### Changed Files
```
crates/code-cli-core/src/swarm.rs
crates/code-cli-tui/src/actions/polling.rs
crates/code-cli-tui/src/commands/approve.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-core swarm`
- [x] `cargo test -p code-cli-tui plan`
- [x] `cargo test -p code-cli-tui consensus_display`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-core -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/plan` no longer exposes full sub-agent prompts in progress/result display.
- [x] Plan consensus output is shown as concise perspective cards.
- [x] Release build succeeds.

---

## [2026-05-05] Session #72 - Plan Workspace UX Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Analyze the `/plan` screen and right workspace panel UX from the provided screenshots.
- Verify implementation paths for plan/swarm rendering and workspace status rendering.
- Score current UX and identify priority fixes before editing.

### Findings
- [x] `/plan` currently exposes raw sub-agent prompts in progress output because swarm progress logs use the full task description.
- [x] Completed plan results include the full task prompt plus agent output, so the result area repeats instructions instead of showing concise plan cards.
- [x] Agent/task identity is confusing: progress lines show both `[agent-n]` and `task-n`, and completion order can make the mapping feel inconsistent.
- [x] The plan screen lacks a clear state model: collecting plans, synthesizing, executing, and done are rendered as ordinary system text.
- [x] The workspace Activity tab over-emphasizes low-level tool result rows and truncates meaningful details in the narrow panel.
- [x] Workspace tabs and status copy mix Korean and English and include noisy internal labels such as `tool_result`.
- [x] The pet block consumes vertical space while dense execution logs need more room.

### Scores
- `/plan` main screen UX: 5.5/10.
- Workspace panel UX during plan: 6.0/10.
- Overall plan workflow UX: 5.8/10.

### Recommended Fix Order
- [ ] Add plan-specific display metadata so progress shows `Agent 1 - Correctness`, not the full prompt.
- [ ] Render plan consensus as structured cards: perspective, status, 3-line summary, expand for full text.
- [ ] Split `/plan` lifecycle into explicit stages: collecting, synthesizing, executing, completed.
- [ ] Teach workspace Activity to group repeated `tool_result` entries by tool/status instead of listing every low-level event.
- [ ] Add a compact/no-pet workspace mode during heavy activity or make the pet area optional by density.
- [ ] Normalize Korean/English labels for plan/workspace UI.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Plan/workspace UX analysis completed.
- [x] Release build succeeds.

---

## [2026-05-05] Session #71 - Clear Command Context Reset

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Verify `/clear` behavior across chat UI, TUI state, and engine/session context.
- Fix clear so it resets conversation context, not just the visible chat transcript.
- Preserve unrelated dirty workspace changes.

### Findings
- [x] `/clear` cleared visible chat state and queued `PendingAction::ClearMessages`.
- [x] Engine `clear_messages()` only cleared the message vector, leaving session-scoped tool context such as `session_id`, `session_allowed`, `read_files`, and `turn_id`.
- [x] TUI clear did not reset every conversation-adjacent cache/state bucket such as streaming stable lines, search targets, session tool counts, and open viewers.

### Completed
- [x] Strengthened `Engine::clear_messages()` so it cancels/waits for any active turn, clears messages, creates a new session id, restores configured auto-approve tools, clears read-before-edit tracking, and clears `turn_id`.
- [x] Added `App::reset_conversation_runtime()` to clear chat cache, tool output viewer data, workspace runtime, streaming render cache, session tool metrics, search/selection state, viewers, background workflow handles, and pending permissions.
- [x] Updated `/clear` to use the full conversation reset helper before showing the clear confirmation message.
- [x] Updated pending clear handling to sync the reset tool context into the cron scheduler when present.
- [x] Updated the clear confirmation copy to say chat and context were cleared.
- [x] Added a core regression test proving clear removes retained message context and tool context.

### Changed Files
```
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/tests.rs
crates/code-cli-tui/src/actions/pending.rs
crates/code-cli-tui/src/app/turn.rs
crates/code-cli-tui/src/commands/session.rs
crates/code-cli-tui/src/i18n.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-core clear_messages`
- [x] `cargo test -p code-cli-tui session`
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-core -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/clear` resets visible chat, retained LLM message context, and session-scoped tool context.
- [x] Release build succeeds.

---

## [2026-05-05] Session #70 - Tool Card Microcopy Polish

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Polish the visible tool-card rows now that rendering is block-based.
- Improve collapsed tool summaries so a junior user can infer status and next action without knowing hidden shortcuts.
- Keep changes scoped to TUI tool display rendering and tests.

### Completed
- [x] Added explicit `done`, `failed`, and `running` labels to collapsed single-tool rows.
- [x] Changed the single-tool action hint from `Ctrl+T details` to clearer `Ctrl+T output`.
- [x] Added aggregate status to collapsed multi-tool rows, prioritizing `failed` over `running` over `done`.
- [x] Changed the multi-tool hint from bare `Ctrl+O` to `Ctrl+O expand`.
- [x] Added regression tests for successful, failed, running, and grouped-failure collapsed rows.
- [x] Fixed TUI clippy warnings in tool rendering, message file-change detection, and mouse click handling.

### Changed Files
```
crates/code-cli-tui/src/tools_display.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/render/messages.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo test -p code-cli-tui changes`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Collapsed tool rows now show direct status and clearer next-action text.
- [x] Release build succeeds.

---

## [2026-05-05] Session #69 - Block-Based Assistant Rendering

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Move assistant transcript rendering from direct string-marker handling to `AssistantBlock` rendering.
- Keep the existing string transcript entry point as a compatibility wrapper.
- Preserve current click targets, collapsed/expanded behavior, and tests.

### Completed
- [x] Rewired `render_assistant_content()` to parse current transcript text into `AssistantBlock` values before rendering.
- [x] Added block-native collapsed and expanded assistant renderers.
- [x] Preserved the existing public string transcript entry point as a compatibility wrapper.
- [x] Removed the old direct string-marker rendering path and dead helper functions.
- [x] Kept hidden `tool-id` and `change` metadata out of rendered UI while preserving click-target behavior.
- [x] Added focused tests for block parsing and block-based collapsed/expanded rendering.

### Changed Files
```
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo test -p code-cli-tui changes`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Assistant transcript rendering now goes through typed blocks instead of ad-hoc marker rendering.
- [x] Release build succeeds.

---

## [2026-05-05] Session #68 - Typed Transcript Block Layer

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Start replacing ad-hoc transcript marker handling with a typed assistant block layer.
- Preserve current session text compatibility during the transition.
- Keep changes scoped to TUI transcript parsing/render support and tests.

### Completed
- [x] Added `AssistantBlock` typed transcript variants for text, tool start/result, tool summary, file change, file preview, status markers, diff hunks, and warnings.
- [x] Added `parse_assistant_blocks()` as the compatibility parser from current text transcript format into typed blocks.
- [x] Rewired message-cache tool target extraction to use typed blocks instead of direct marker scanning.
- [x] Rewired message-cache file-change target extraction to use typed blocks.
- [x] Added focused tests proving tool/change metadata is extracted as typed blocks.

### Changed Files
```
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo test -p code-cli-tui changes`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] TUI transcript handling now has a typed block compatibility layer.
- [x] Tool/change click metadata extraction no longer depends on direct ad-hoc marker scans.
- [x] Release build succeeds.

---

## [2026-05-05] Session #67 - File Change Detail Jump

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Connect Edit/Write file-change cards more directly to the `/changes` detail surface.
- Keep existing `/changes` journal model unless a small UI index addition is enough.
- Preserve existing dirty workspace changes.

### Completed
- [x] Added hidden `[change:op|path]` metadata to file-change transcript cards.
- [x] Updated file-change rendering so hidden metadata is not shown in chat or streaming output.
- [x] Added message-cache change targets and visible-row target publishing.
- [x] Changed chat mouse behavior so clicking a file-change card opens the matching `/changes` diff detail.
- [x] Added direct `open_changes_viewer_for(path, op)` support while preserving normal `/changes` list mode.
- [x] Prevented mouse clicks from passing through the `/changes` overlay.
- [x] Added tests for change target mapping and metadata hiding.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/app/messages.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/render/streaming.rs
crates/code-cli-tui/src/stream/file_change.rs
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui changes`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] File-change cards now open the matching `/changes` diff detail directly when clicked.
- [x] Hidden change metadata stays out of chat rendering.
- [x] Release build succeeds.

---

## [2026-05-05] Session #66 - Chat Tool Detail Jump

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Let users open the exact `Ctrl+T` tool output from a chat tool line.
- Prefer deterministic `tool_use_id` mapping over name/row heuristics.
- Keep changes scoped to TUI transcript rendering, mouse handling, and tests.

### Completed
- [x] Added hidden `[tool-id:...]` metadata to tool-start transcript lines.
- [x] Updated tool-line parsing so rendered chat hides the internal id while preserving old transcript compatibility.
- [x] Added message-cache tool-id metadata and visible-row target publishing during message rendering.
- [x] Changed chat mouse click behavior so clicking a mapped tool line opens the matching `Ctrl+T` tool output record.
- [x] Kept fallback behavior: unmapped tool rows still toggle collapsed/expanded tools.
- [x] Added tests for expanded/collapsed tool-id mapping and windowed tool-id slicing.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/app/messages.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/render/streaming.rs
crates/code-cli-tui/src/stream/tool_lifecycle.rs
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui messages`
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo test -p code-cli-tui overlay_tool_output`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Chat tool lines can now open the exact `Ctrl+T` output record when a tool id is available.
- [x] Running/not-yet-recorded tool rows show a clear not-ready toast instead of pretending to open output.
- [x] Release build succeeds.

---

## [2026-05-05] Session #65 - Tool Output Overlay UX

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Improve `Ctrl+T` tool output overlay discoverability and scan quality.
- Preserve existing tool output data model unless a small metadata addition is necessary.
- Keep changes scoped to TUI overlay rendering and tests.

### Completed
- [x] Improved `Ctrl+T` overlay title to show filtered selection position, match count, total records, and selected tool name.
- [x] Added a three-line header with status, tool name, record number, output size, summary, filter, search, and key actions.
- [x] Added compact char-count formatting for large outputs.
- [x] Kept the existing `ToolOutputRecord` data model intact.
- [x] Added focused tests for overlay header, filters, compact size labels, and scroll clamping.

### Changed Files
```
crates/code-cli-tui/src/render/overlay_tool_output.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui overlay_tool_output`
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `Ctrl+T` tool output overlay now carries enough context to connect raw output back to the chat tool line.
- [x] Existing dirty workspace changes were preserved.
- [x] Release build succeeds.

---

## [2026-05-05] Session #64 - Tool Response UI Structure Pass

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Continue tool response UI/UX improvements after Session #63.
- Reduce fragile ad-hoc parsing around tool transcript lines.
- Keep changes scoped to TUI rendering and tests.

### Completed
- [x] Added a private `TranscriptLine` enum/parser for assistant transcript marker lines.
- [x] Replaced repeated ad-hoc tool start/result/status marker checks in collapsed and expanded rendering with the parser.
- [x] Preserved the existing text transcript format while making the renderer easier to evolve toward a typed model later.
- [x] Centralized text-based error detection so collapsed/expanded tool status color handles `error ...` and `command failed ...` summaries.
- [x] Added parser coverage and collapsed-view details-hint coverage in `tools_display` tests.

### Changed Files
```
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Tool transcript rendering now uses a centralized parser instead of repeated marker checks.
- [x] UI behavior is preserved, with regression coverage for parser and details hint.
- [x] Release build succeeds.

---

## [2026-05-05] Session #63 - Tool Response UI Improvements

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Improve LLM/tool response UI in priority order.
- Keep changes scoped to tool display formatting, tool lifecycle summaries, and discoverability.

### Completed
- [x] Improved `Read` completion summaries to show the short file path and read range when the tool output footer includes it.
- [x] Improved `Edit` and `Write` completion summaries to state the changed file, line delta, and whether the change was applied or saved.
- [x] Improved `Bash` completion summaries to show success, empty-output state, or first meaningful output line.
- [x] Added tool-specific error summaries for `Read` and `Bash`.
- [x] Added a `Ctrl+T details` hint to single-tool collapsed rendering.
- [x] Added focused unit tests for the new tool result formatter behavior.

### Changed Files
```
crates/code-cli-tui/src/stream/tool_lifecycle.rs
crates/code-cli-tui/src/tools_display.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui tool_lifecycle`
- [x] `cargo test -p code-cli-tui tools_display`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Tool response UI improvements completed in priority order.
- [x] Existing dirty workspace changes were preserved.
- [x] Release build succeeds.

---

## [2026-05-05] Session #62 - Tool Response UI Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Analyze current LLM/tool response UI for `Read`, `Edit`, `Write`, `Bash`, and related tool activity.
- Score current UX and identify problems before proposing changes.

### Findings
- [x] Current main chat already renders tool starts as compact labels like `Read(path)`, `Update(path)`, `Write(path)`, and `Bash($ command)`.
- [x] Tool output is split across chat transcript, live streaming tail, side-panel Activity/Files/Checks tabs, `Ctrl+T` tool-output overlay, and `/changes`.
- [x] The split is powerful but inconsistent: chat shows compact summaries, side panel tracks activity/files, and full output requires a separate overlay.
- [x] Default collapsed mode hides most per-tool result lines, so users may not notice how to inspect details unless they know `Ctrl+O`, side-panel click, or `Ctrl+T`.
- [x] `Read` result summaries show only line counts, not file ranges, preview, or whether truncation occurred.
- [x] `Edit`/`Write` have a compact file-change card, but it shows only one preview line and does not visually distinguish dry diff review from already-applied mutation.
- [x] `Bash` result summaries rely on the first output line, which can be noisy or misleading for commands with warnings/progress before the actual result.
- [x] The internal chat representation uses glyph-prefixed plain text markers, so rendering behavior depends on string parsing rather than a typed UI model.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Current tool-response UI analysis completed with score and issues.
- [x] No code fixes were applied beyond this work log update.
- [x] Release build succeeds.

---

## [2026-05-05] Session #61 - Subagent Plan Debug Fixes

### Session Start
- [x] Continued from Session #60 analysis.
- [x] Checked target-file dirty diffs before editing.
- [x] Preserved unrelated existing workspace changes.

### Scope
- Fix sub-agent, `/plan`, and `/debug` issues in priority order.
- Include UI/UX improvements for consensus workflows.

### Completed
- [x] Added read-only swarm configuration with permission-mode override.
- [x] Forced `/plan` and `/debug` consensus sub-agents into `PermissionMode::Plan`.
- [x] Limited consensus sub-agents to local read/search tools only (`Read`, `Grep`, `Glob`).
- [x] Added distinct planning/debugging perspectives instead of running three identical prompts.
- [x] Blocked `/plan` and `/debug` startup when another background job is already running.
- [x] Included failed swarm task output in displayed results.
- [x] Prevented consensus synthesis/execution when any sub-agent fails or no agent completes.
- [x] Updated background labels and side-panel operation mode for plan/debug consensus workflows.
- [x] Removed stale `subagent_type=Explore` guidance from the system prompt.
- [x] Added focused regression tests for read-only swarm config and plan/debug prompts.

### Changed Files
```
crates/code-cli-core/prompts/system.md
crates/code-cli-core/src/swarm.rs
crates/code-cli-tui/src/actions/pending.rs
crates/code-cli-tui/src/actions/polling.rs
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/commands/approve.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/session.rs
crates/code-cli-tui/src/commands/swarm.rs
crates/code-cli-tui/src/render/side_panel/status.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-core swarm`
- [x] `cargo test -p code-cli-tui plan`
- [x] `cargo test -p code-cli-tui debug`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/plan` and `/debug` now gather read-only consensus first, then execute only after all sub-agents complete successfully.
- [x] General `/swarm` and `/subagent` retain the default execution-capable behavior.
- [x] Release build succeeds.

---

## [2026-05-05] Session #60 - Subagent Plan Debug Feature Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Analyze sub-agent, `/plan`, and `/debug` functionality for correctness, safety, and product-quality issues.
- Produce scored findings without applying code fixes.

### Findings
- [x] Sub-agent and swarm registries are narrower than the parent runtime, missing several first-class tools such as Git/LSP/Task/GraphQuery/MCP/plan-worktree depending on entry point.
- [x] `/plan` and `/debug` claim plan-only/debug-only sub-agent behavior by prompt text, but the spawned swarm agents still receive mutating tools and inherit the caller's permission mode.
- [x] `/plan` and `/debug` do not reject an already-running background job before setting `consensus_workflow`, allowing stale workflow state to be consumed by a later unrelated swarm completion.
- [x] Consensus workflows run three identical prompts rather than independent roles or partitions, so the "consensus" is expensive self-duplication rather than true coverage.
- [x] Swarm completion synthesizes and executes even when some or all sub-agent tasks failed because failed results are omitted from `completed_results`.
- [x] Background swarm/sub-agent turns have no externally wired cancellation token and use `permission_tx: None`, so interactive approval cannot work inside delegated agents.
- [x] System prompt references `subagent_type=Explore`, but `AgentTool` exposes only `prompt` and optional `model`.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Analysis completed with scored findings for sub-agent, `/plan`, and `/debug`.
- [x] No code fixes were applied beyond the required `WORKLOG.md` session entry.
- [x] Release build succeeds.

---

## [2026-05-02] Session #59 - Commit And Push To code-cli CLI Remote

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Commit the current workspace changes.
- Push the commit to `<internal>

### Completed
- [x] Confirmed the existing workspace changes build successfully.
- [x] Prepared the current workspace state for commit and push.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Current workspace changes are ready to commit.
- [x] Release build succeeds before push.
- [x] Push target is `<internal>

---

## [2026-05-02] Session #58 - Command And Tool Fixes

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Fix the command and tool issues from Session #57 in priority order.
- Keep changes scoped to command dispatch, tool registry, permission gating, and affected tools.

### Completed
- [x] Fix command palette/menu argument handling.
- [x] Include dynamic skill commands in `/help`.
- [x] Make one-shot skill slash execution apply skill metadata for the turn.
- [x] Reject duplicate tool names at registry insertion time.
- [x] Prevent hook approval from bypassing hard permission-mode boundaries.
- [x] Fix Glob ordering and ignored directory behavior.
- [x] Allow explicit Grep searches under dot directories.
- [x] Make Read surface line-read errors.
- [x] Enforce read-before-modify for Write and Edit.

### Verification
- [x] Focused tests
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Command palette/menu dispatch now preserves argument-taking commands instead of executing unsafe empty commands.
- [x] Skill slash commands are visible in dynamic help and one-shot skill invocation applies skill metadata for that turn.
- [x] Tool registry, permission gating, Glob, Grep, Read, Write, and Edit behavior now matches the documented safety model.
- [x] Focused tests, package tests for `code-cli-tools` and `code-cli-tui`, workspace check, rustfmt check, and release build all pass.

---

## [2026-05-02] Session #57 - Command And Tool Issue Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked dirty worktree before analysis.

### Scope
- Review slash command and tool execution surfaces for correctness issues.
- Focus on dispatch, menu/palette behavior, permission flow, tool registry, and tool orchestration.

### Findings
- [x] Command palette uses a separate hardcoded `command_needs_typed_arg` list instead of `SlashCommandItem.has_args`; `/init` is marked as argument-taking but still executes immediately from the palette and starts an AGENTS.md-writing turn.
- [x] `/help` still renders only static `SLASH_COMMANDS`, so dynamic skill slash commands are hidden from help even though they appear in menu/palette.
- [x] `/<skill-name>` dispatch treats the skill as an alias expansion only; it does not activate the skill body/tools metadata through the active skill path for that turn.
- [x] ToolRegistry accepts duplicate tool names and exposes duplicate tool definitions while runtime `find()` returns only the first match; MCP tools can collide with built-ins or other MCP servers.
- [x] PreToolUse hook approval sets `pre_approved`, causing the central permission-mode gate to be skipped; custom/MCP tools with default `check_permissions` can bypass plan/default gating if a hook approves them.
- [x] Glob promises mtime-sorted output but never sorts and truncates walker-order results at 100; it also lacks Grep's hidden/ignored directory filters.
- [x] Grep filters hidden directories before walking, which can make explicit searches under `.code-cli`, `.github`, or other dot directories silently return no matches.
- [x] Read silently stops on `next_line()` decode/read errors and returns partial content as success.
- [x] Write describes a mandatory read-before-overwrite guard, but the implementation does not enforce prior reads.

### Verification
- [x] `cargo build --release`

### Session End
- [x] Command and tool issue analysis completed with concrete file/line references for follow-up fixes.
- [x] No code fixes were applied in this session beyond the required work log update.
- [x] Release build succeeds.

---

## [2026-05-02] Session #56 - Skill Slash Command Registration

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing.

### Scope
- Investigate why newly created code-cli skills are available as skill files but do not appear in slash command completion.
- Ensure skill creation refreshes or registers slash-command-visible skill entries.

### Completed
- [x] Traced `/skill` execution and confirmed `/<skill-name>` dispatch existed but menu/palette candidates came only from static `SLASH_COMMANDS`.
- [x] Added slash-command-visible skill entries built from `SkillRegistry`, skipping invalid or built-in-colliding skill names.
- [x] Changed the slash menu to store concrete command items instead of static command indexes.
- [x] Added command palette support for dynamic skill commands.
- [x] Reloaded skill registry from disk when opening slash menu, opening command palette, dispatching a skill command, and syncing skills before user submit.
- [x] Added focused regression coverage for slash menu and command palette skill entries.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/command_palette.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/event/keys/menu.rs
crates/code-cli-tui/src/event/keys/picker.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/render/overlays.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui command_palette`
- [x] `cargo test -p code-cli-tui slash_command_items_include_registered_skills`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Newly created skill files are reloaded into the TUI registry before slash-command discovery and before the next user submit.
- [x] Registered skills now appear as `/<skill-name>` entries in both the slash menu and command palette.
- [x] Release build succeeds.

---

## [2026-05-02] Session #55 - Runtime Modes Documentation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Document API provider vs CLI provider runtime ownership in detail.
- Clarify how code-cli skills, hooks, MCP, permissions, and tools behave in each runtime.

### Completed
- [x] Added `docs/RUNTIME_MODES.md` with detailed API-vs-CLI runtime behavior.
- [x] Documented the short capability matrix for skills, hooks, MCP, tools, permissions, and ownership.
- [x] Documented API provider flow as code-cli-native tool/hook/MCP execution.
- [x] Documented CLI provider flow as managed external CLI execution with code-cli prompt/cwd/permission preflight.
- [x] Documented which hook events still run in CLI mode and which native tool hooks do not apply to external CLI internal tools.
- [x] Documented MCP as first-class code-cli tools in API mode and configuration-only/context in CLI mode.
- [x] Linked the new document from `README.md`, `docs/INDEX.md`, and `docs/PROVIDERS.md`.

### Changed Files
```
README.md
docs/INDEX.md
docs/PROVIDERS.md
docs/RUNTIME_MODES.md
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] Link/text search for `RUNTIME_MODES.md` references.
- [x] Attempted `python scripts\audit_docs.py --json`; script is not present in this working tree.

### Session End
- [x] Runtime ownership is now documented explicitly for API and CLI providers.
- [x] Release build succeeds.

---

## [2026-05-02] Session #54 - API vs CLI Runtime Separation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Separate API-provider behavior from managed CLI-provider behavior in the runtime prompt.
- Make it explicit that code-cli native tools/hooks/MCP execute inside code-cli only for API provider turns.
- Keep managed CLI providers as external backends that receive guidance/config context but not code-cli's native tool registry.

### Completed
- [x] Added provider-runtime prompt section generated per turn.
- [x] API provider prompt now says to use native code-cli tools and registered MCP tools from the supplied tool list.
- [x] API provider prompt now says code-cli executes tool calls, permission checks, hooks, and MCP calls inside its own turn loop.
- [x] Managed CLI prompt now says the external CLI does not receive code-cli's native tool registry.
- [x] Managed CLI prompt now says code-cli still owns cwd, permission preflight, skills, hooks, and MCP configuration, and setup should be done by editing code-cli files.
- [x] Added regression coverage for both API-provider and managed-CLI prompt paths.

### Changed Files
```
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core provider_prompt`
- [x] `cargo test -p code-cli-core managed_cli_prompt_separates_external_cli_from_code_cli_native_tools`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] API provider path is now explicitly the code-cli-native tool/hook/MCP runtime path.
- [x] CLI provider path is now explicitly an external managed backend path without code-cli native tool registry access.
- [x] Release build succeeds.

---

## [2026-05-02] Session #53 - Runtime Ownership Verification

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Precisely verify whether `code-cli` is the runtime owner while Claude/Codex/Gemini act only as LLM/CLI backends.
- Trace provider creation, Engine initialization, skills, hooks, MCP, completion request building, and managed CLI spawning.

### Findings
- [x] `src/main.rs` creates the provider from code-cli config, captures code-cli cwd, initializes `.code-cli`, builds code-cli tool registry, connects MCP servers, then passes the registry/runtime into TUI/print/server.
- [x] `Engine::new_with_agent_runtime` owns memory, project config, system prompt, hook manager, skill hook merging, and tool context.
- [x] TUI loads code-cli skills through `SkillRegistry::load`, syncs skill catalog/bodies into the Engine prompt, and fires SessionStart/SessionEnd hooks through code-cli's HookManager.
- [x] `build_completion_request` packages code-cli messages, system prompt, tool definitions, permission mode, and cwd into the provider request.
- [x] `CliProvider` wraps Claude/Codex/Gemini as child processes. All three include code-cli's system prompt; Codex receives the prompt through stdin, Claude/Gemini through CLI prompt args.
- [x] Managed CLI child processes are launched with code-cli's effective cwd.
- [x] Managed CLI permission preflight is common for every provider where `is_managed_agent()` is true.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Confirmed runtime ownership: users run `code-cli`; Claude/Codex/Gemini are backend child processes in CLI mode, not owners of code-cli skills/hooks/MCP.
- [x] Release build succeeds.

---

## [2026-05-02] Session #52 - Hook And MCP Prompt Guard

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked hook and MCP implementation paths for the same external-tool confusion seen with skills.

### Scope
- Prevent managed CLI providers from confusing code-cli hooks or MCP configuration with Claude Code plugins or external management tools.
- Keep hooks and MCP described as code-cli-owned file/config flows.

### Completed
- [x] Confirmed hooks are code-cli file-backed configuration: `.code-cli/settings.local.json`, `.code-cli/settings.json`, `.code-cli/hooks.toml`, and skill frontmatter `hooks:`.
- [x] Confirmed MCP servers are code-cli config-backed entries under `[mcp.<name>]` in `~/.code-cli/config.toml` or `.code-cli/config.toml`.
- [x] Added base prompt guidance not to invoke external hook tools, Claude Code plugins, plugin aliases, or external MCP/plugin managers for code-cli hooks/MCP.
- [x] Added regression coverage for hook and MCP prompt guidance.

### Changed Files
```
crates/code-cli-core/prompts/system.md
crates/code-cli-core/src/engine/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core system_prompt_defines_hooks_and_mcp_as_code_cli_configuration`
- [x] `cargo test -p code-cli-core hook`
- [x] `cargo test -p code-cli-mcp`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Hook creation is now described as direct `.code-cli` config editing, not external hook/plugin execution.
- [x] MCP setup is now described as direct code-cli `config.toml` editing, not external MCP/plugin manager execution.
- [x] Release build succeeds.

---

## [2026-05-02] Session #51 - code-cli Skill Creation Guard

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Investigated why a request to create a code-cli skill launched a Claude Code plugin skill instead.

### Scope
- Prevent managed Claude CLI from confusing code-cli skills with Claude Code's external `Skill` tool or plugin aliases.
- Make the prompt explicitly define code-cli skills as local `SKILL.md` files.

### Completed
- [x] Replaced the incorrect Claude Code-style `Use the Skill tool` instruction in code-cli's base system prompt.
- [x] Added explicit guidance that code-cli skills live under `.code-cli/skills/<name>/SKILL.md` or `~/.code-cli/skills/<name>/SKILL.md`.
- [x] Added explicit guidance not to invoke external Skill tools, Claude Code plugins, or plugin aliases for code-cli skills.
- [x] Updated the skill catalog prompt with the same warning.
- [x] Added regression coverage for the base prompt and skill catalog prompt.

### Changed Files
```
crates/code-cli-core/prompts/system.md
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core skill`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Root cause documented: the base prompt still told managed Claude to use a `Skill` tool, which belongs to Claude Code plugins rather than code-cli.
- [x] code-cli skill creation is now described as direct `SKILL.md` file creation/editing.
- [x] Release build succeeds.

---

## [2026-05-02] Session #50 - Compound Shell Prompt Guard

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Investigated repeated `Bash command contains multiple operations` failures.

### Scope
- Explain why compound shell commands keep failing under external CLI tool safety checks.
- Reduce the chance that managed CLI providers generate shell commands with pipes, redirection, fallback operators, or mixed Windows/Unix syntax for repo inspection.

### Completed
- [x] Added environment prompt guidance to prefer Glob/Grep/Read for repository inspection.
- [x] Added environment prompt guidance to keep shell commands to one operation and avoid pipes, redirection, fallbacks, and command chains.
- [x] Added environment prompt guidance not to mix Windows cmd syntax with Unix shell syntax.
- [x] Updated the internal Bash tool description to stop recommending command chains.
- [x] Added regression coverage for the shell-inspection prompt guidance.

### Changed Files
```
crates/code-cli-core/src/engine/prompt.rs
crates/code-cli-core/src/engine/tests.rs
crates/code-cli-tools/src/bash.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core system_prompt_discourages_compound_shell_inspection`
- [x] `cargo check -p code-cli-tools`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Root cause documented: external CLI Bash safety rejected compound shell syntax before approval could happen.
- [x] Prompt and Bash tool guidance now steer models away from compound shell repo-inspection commands.
- [x] Release build succeeds.

---

## [2026-05-02] Session #49 - Managed CLI Permission Preflight

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #48 managed CLI permission guard.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a code-cli-owned permission decision before managed CLI providers are launched.
- Support the TUI's existing `1/2/3` permission flow for Claude/Codex/Gemini CLI edit access.
- Keep bypass mode non-interactive and keep read-only mode read-only.

### Completed
- [x] Added managed CLI edit preflight before provider stream creation.
- [x] Added `1/2/3` permission handling semantics for default-mode managed CLI providers:
  - `1` allows edits for the current turn by sending `accept-edits` to the child CLI.
  - `2` records session allowance and sends `accept-edits`.
  - `3` continues the managed CLI turn in read-only `plan` mode.
- [x] Preserved bypass and explicit accept-edits behavior without extra prompts.
- [x] Improved TUI denial messaging so the managed CLI `3` path says read-only instead of denied.
- [x] Added regression coverage for read-only fallback, allow-once, and allow-for-session.
- [x] Verified formatting, focused tests, workspace check, Gemini parser tests, and release build.

### Changed Files
```
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/query/stream.rs
crates/code-cli-core/src/query/tests.rs
crates/code-cli-tui/src/event/keys/permission.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core managed_cli`
- [x] `cargo test -p code-cli-provider cli_provider::tests::gemini_parser`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Managed CLI providers now ask code-cli for edit permission before the external CLI starts.
- [x] Default mode no longer leaves Claude/Gemini/Codex to ask an unanswerable internal write prompt.
- [x] Release build succeeds.

---

## [2026-05-02] Session #48 - Managed CLI Default Permission Guard

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #47 managed CLI provider changes.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Prevent managed Claude CLI from reaching an unanswerable internal write permission prompt.
- In code-cli default permission mode, run Claude CLI in read-only/plan mode.
- Require explicit code-cli permission escalation before Claude CLI can perform edits.

### Completed
- [x] Changed Claude CLI permission mapping so code-cli `default` runs Claude in `plan` mode.
- [x] Preserved explicit `accept-edits` -> Claude `acceptEdits`.
- [x] Preserved explicit `bypass` -> Claude `bypassPermissions`.
- [x] Added regression coverage for default-to-plan mapping.

### Changed Files
```
crates/code-cli-provider/src/cli_provider/command.rs
crates/code-cli-provider/src/cli_provider/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-provider cli_provider::tests::claude`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Claude CLI no longer creates unanswerable internal write permission prompts in code-cli default mode.
- [x] Users must opt into edit-capable Claude CLI execution with `/approve accept-edits` or bypass mode.
- [x] Release build succeeds.

---

## [2026-05-02] Session #47 - Managed CLI CWD Propagation Fix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #46 cwd/tool failure analysis.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix the root execution-model issue behind external project tests.
- Ensure managed CLI providers run from code-cli's effective project cwd instead of relying on ambient process state.
- Keep `~/.code-cli` as config/state only, not as a project root.

### Completed
- [x] Added `cwd` to `CompletionRequest` so provider calls carry the effective project root explicitly.
- [x] Populated request `cwd` from `ToolContext.cwd` in the normal turn loop.
- [x] Updated managed CLI runtime to call `.current_dir(cwd)` when spawning child CLIs.
- [x] Changed Codex CLI provider to include code-cli's system/runtime prompt via stdin instead of dropping it.
- [x] Strengthened environment prompt rules: primary cwd is the project root, `~/.code-cli` is config/state only, and guessed memory paths such as `/memory/MEMORY.md` must not be read.
- [x] Added a CLI provider regression test proving Codex prompt construction includes system context.

### Changed Files
```
crates/code-cli-provider/src/types.rs
crates/code-cli-core/src/query/request.rs
crates/code-cli-core/src/compaction.rs
crates/code-cli-core/src/engine/prompt.rs
crates/code-cli-provider/src/cli_provider.rs
crates/code-cli-provider/src/cli_provider/config.rs
crates/code-cli-provider/src/cli_provider/runtime.rs
crates/code-cli-provider/src/cli_provider/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-provider cli_provider`
- [x] `cargo test -p code-cli-provider cli_provider::tests::gemini_parser`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Managed CLI providers now use code-cli's effective project cwd instead of ambient process cwd.
- [x] Codex receives cwd/project-root guidance through stdin.
- [x] Gemini was checked: it already includes system context and now inherits the same explicit cwd spawn path.
- [x] Release build succeeds.

---

## [2026-05-02] Session #46 - Tool Path And Permission Failure Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and recent tool/permission-related work.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Analyze reported external test failures where Glob found only one file, Read looked under the wrong working directory, and Bash/PowerShell commands were rejected by permission checks.
- Identify whether the issue is project setup, current working directory handling, or command permission parsing.

### Findings
- [x] Root cause is primarily launch directory mismatch: the reported session says its current working directory is `C:\haifer`, while the project is under `C:\haiferproject\haifer-code`.
- [x] `src/main.rs` initializes the engine and tool context from `std::env::current_dir()`, so all local tools inherit the directory from which `code-cli` was launched.
- [x] `Glob` defaults its search base to `ctx.cwd`, validates against that cwd, then walks only that base path. Finding one file is consistent with running in the wrong directory.
- [x] `Read` resolves relative paths against `ctx.cwd` and rejects/looks up files based on that same root. The `/memory/MEMORY.md` failure is not project memory; it is a model/tool call to a path that does not exist in the active cwd.
- [x] Bash approval is expected in default/accept-edits modes; shell execution is intentionally gated.
- [x] `powershell` is classified as a dangerous executor in code-cli's Bash permission classifier, and external CLI/sandbox layers may also reject PowerShell syntax before code-cli gets a useful result.
- [x] For managed CLI providers, code-cli currently spawns the child CLI without setting an explicit `.current_dir(...)`, so the child inherits the `code-cli` process cwd.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Analysis completed: reported failures are explained by wrong launch cwd plus expected/over-strict shell permission behavior.
- [x] Release build succeeds.

---

## [2026-05-02] Session #45 - Restore Orange TUI Logo

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and current TUI/render dirty worktree.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Restore the welcome logo color to the original orange tone.
- Keep the change limited to TUI welcome rendering.

### Completed
- [x] Changed welcome rendering to treat the initial block before the copyright line as the logo block.
- [x] Applied the original brand orange `RGB(215,119,87)` directly to welcome logo lines.
- [x] Added a regression test proving the logo block renders orange while the copyright line remains dim.

### Changed Files
```
crates/code-cli-tui/src/render/messages.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui welcome_logo`
- [x] `cargo test -p code-cli-tui render::messages`
- [x] `cargo check -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Welcome logo color is restored to orange.
- [x] Release build succeeds.

---

## [2026-05-02] Session #44 - TUI Overlay Maintainability Split

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #43 remaining maintainability/release hygiene priorities.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Remove the current 800-line hard-cap risk from `crates/code-cli-tui/src/render/overlays.rs`.
- Split overlay rendering into focused modules without changing behavior.
- Keep verification tight around TUI/render code and final release build.

### Completed
- [x] Split overlay shared helpers into `crates/code-cli-tui/src/render/overlay_shared.rs`.
- [x] Moved picker overlay rendering into `crates/code-cli-tui/src/render/overlay_picker.rs`.
- [x] Moved tool-output viewer and shortcut help overlay into `crates/code-cli-tui/src/render/overlay_tool_output.rs`.
- [x] Reduced `crates/code-cli-tui/src/render/overlays.rs` from 801 lines to 355 lines.
- [x] Split status-bar quota/rate-limit formatting into `crates/code-cli-tui/src/render/status_quota.rs`.
- [x] Reduced `crates/code-cli-tui/src/render/status.rs` from 509 lines to below the 500-line project warning threshold.
- [x] Confirmed no tracked Rust file remains over the 800-line hard cap.

### Changed Files
```
crates/code-cli-tui/src/render/mod.rs
crates/code-cli-tui/src/render/overlays.rs
crates/code-cli-tui/src/render/overlay_picker.rs
crates/code-cli-tui/src/render/overlay_shared.rs
crates/code-cli-tui/src/render/overlay_tool_output.rs
crates/code-cli-tui/src/render/status.rs
crates/code-cli-tui/src/render/status_quota.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-tui`
- [x] `cargo test -p code-cli-tui render`
- [x] `cargo check --workspace`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1`
- [x] `cargo build --release`
- [x] `git ls-files '*.rs'` line-count check: 0 tracked Rust files over 800 lines, 15 tracked Rust files still over 500 lines.

### Session End
- [x] TUI overlay hard-cap risk is removed.
- [x] Render module files are now all below 500 lines.
- [x] Release build succeeds.

---

## [2026-05-02] Session #43 - Product Readiness Priority Fixes

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #42 priority findings.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix the next highest product-readiness issues from Session #42.
- Restore readable user-facing docs for install, usage, architecture, and API behavior.
- Align API documentation with the actual localhost security model.
- Improve `code-cli install` by reporting whether the install directory is on PATH.

### Completed
- [x] Rewrote the primary user-facing docs in readable ASCII/English to remove corrupted text.
- [x] Updated API docs to match actual server behavior: default `127.0.0.1`, localhost-only CORS, no bearer auth for local use, and warning for non-localhost binding.
- [x] Rewrote README, docs index, usage, architecture, config, providers, tools, internals, skills, and hooks docs.
- [x] Added PATH detection after `code-cli install` copies the release binary to `~/.cargo/bin`.
- [x] `code-cli install` now only says it can run from anywhere when `~/.cargo/bin` is actually on PATH; otherwise it prints a concrete warning.
- [x] Cleaned remaining corrupted comments in touched main/server surfaces.

### Changed Files
```
README.md
src/main.rs
crates/code-cli-server/src/lib.rs
docs/API.md
docs/ARCHITECTURE.md
docs/CONFIG.md
docs/HOOKS.md
docs/INDEX.md
docs/INTERNALS.md
docs/PROVIDERS.md
docs/SKILLS.md
docs/TOOLS.md
docs/USAGE.md
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo run -- install --help`
- [x] `rg -n "夷|�|꾨|諛|紐|蹂|媛|袁|筌|鈺|獄|\?\?" src\main.rs crates\code-cli-server\src\lib.rs README.md docs`
- [x] `rg -n "0\.0\.0\.0:<port>|cors::Any|tower_http::cors::Any|모든 오리진" README.md docs`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1`

### Session End
- [x] Product-readiness priority fixes completed for docs, API contract documentation, and install PATH reporting.
- [x] Release build succeeds.

---

## [2026-05-02] Session #42 - Product Problem Scoring

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and unresolved release-readiness/maintainability findings.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Evaluate current code-cli product problems and provide a score.
- Focus on product readiness, user-facing polish, release risk, maintainability, and verification status.

### Findings
- [x] Core Rust quality is healthy: format, check, clippy, tests, and release build pass.
- [x] Product readiness is held back by corrupted Korean/Unicode documentation text in README/docs.
- [x] API documentation still contradicts server implementation by describing `0.0.0.0` binding and wildcard CORS while code defaults to localhost and localhost-only CORS.
- [x] `code-cli install` is still a developer/source-checkout install flow and does not verify that `~/.cargo/bin` is actually on PATH.
- [x] Release hygiene remains the biggest shipping risk: current working tree has 141 changed/untracked entries and a very large diff.
- [x] Maintainability risk remains: 17 tracked Rust files exceed the 500-line soft limit, with one tracked file over the 800-line hard budget.
- [x] `cargo audit` is not installed locally, though CI contains an audit job.

### Score
- Overall product score: 6.2 / 10.
- Rationale: the compiled core and tests are strong enough for active development, but the product is not release-ready because docs are unreliable, install UX is not end-user grade, release state is uncontrolled, and maintainability budget is still being exceeded.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo run -- --help`
- [x] `cargo run -- install --help`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`
- [x] `cargo audit` attempted; unavailable locally.

### Session End
- [x] Product problem score and findings recorded.
- [x] Release build succeeds.

---

## [2026-05-02] Session #41 - Short Product Name

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #40 long branding change.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Shorten the user-facing product name to `code-cli`.
- Keep lowercase `code-cli` command/binary/package references unchanged.

### Completed
- [x] Replaced current user-facing long product name with `code-cli`.
- [x] Kept literal command/package/path references as `code-cli`, `.code-cli`, and `~/.code-cli`.
- [x] Shortened CLI help/about, setup banner, TUI labels/header, prompts, README/docs headings, AGENTS project description, server log/startup text, and User-Agent.
- [x] Repaired files touched by the bulk rename so checked Rust/Markdown/Cargo files remain valid UTF-8.

### Changed Files
```
AGENTS.md
Cargo.toml
README.md
src/main.rs
crates/code-cli-core/prompts/system.md
crates/code-cli-core/src/agent_tool.rs
crates/code-cli-core/src/config.rs
crates/code-cli-core/src/hooks.rs
crates/code-cli-core/src/setup.rs
crates/code-cli-core/src/swarm.rs
crates/code-cli-provider/src/cli_provider.rs
crates/code-cli-server/src/lib.rs
crates/code-cli-tools/src/web_fetch.rs
crates/code-cli-tools/src/web_search.rs
crates/code-cli-tui/src/commands/init.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/i18n.rs
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/render/streaming.rs
docs/API.md
docs/ARCHITECTURE.md
docs/CONFIG.md
docs/INDEX.md
docs/INTERNALS.md
docs/PROVIDERS.md
docs/TOOLS.md
docs/USAGE.md
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tui assistant_cache`
- [x] `cargo run -- --help`
- [x] `cargo build --release`
- [x] Strict UTF-8 read check for Rust, Markdown, and `Cargo.toml` files.
- [x] `rg -n "code-cli AI Coding Agent CLI|code-cli-AI-Coding-Agent-CLI|HaiferCode" README.md docs src crates Cargo.toml AGENTS.md`

### Session End
- [x] User-facing product name is now `code-cli`.
- [x] Release build succeeds.

---

## [2026-05-02] Session #40 - Product Name Standardization

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #38/#39 branding finding.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Standardize user-facing product wording to `code-cli`.
- Keep the lowercase `code-cli` command/binary/package references unchanged where they are literal commands or paths.

### Completed
- [x] Updated CLI help/about text, API server startup/log text, setup banner, agent prompts, TUI welcome/exit labels, HTTP user-agent token, docs headings, README heading, package author metadata, and current AGENTS project description.
- [x] Preserved lowercase `code-cli` for the executable, command examples, package name checks, and `.code-cli` paths.
- [x] Confirmed no `HaiferCode` or standalone `code-cli` remains in current user-facing source/docs scope: `README.md`, `docs`, `src`, `crates`, `Cargo.toml`, and `AGENTS.md`.

### Changed Files
```
AGENTS.md
Cargo.toml
README.md
src/main.rs
crates/code-cli-core/prompts/system.md
crates/code-cli-core/src/agent_tool.rs
crates/code-cli-core/src/config.rs
crates/code-cli-core/src/hooks.rs
crates/code-cli-core/src/setup.rs
crates/code-cli-core/src/swarm.rs
crates/code-cli-provider/src/cli_provider.rs
crates/code-cli-server/src/lib.rs
crates/code-cli-tools/src/web_fetch.rs
crates/code-cli-tools/src/web_search.rs
crates/code-cli-tui/src/commands/init.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/i18n.rs
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/render/streaming.rs
docs/API.md
docs/ARCHITECTURE.md
docs/CONFIG.md
docs/INDEX.md
docs/INTERNALS.md
docs/PROVIDERS.md
docs/TOOLS.md
docs/USAGE.md
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui assistant_cache`
- [x] `cargo check --workspace`
- [x] `cargo run -- --help`
- [x] `cargo build --release`
- [x] `rg -n "HaiferCode" README.md docs src crates Cargo.toml AGENTS.md`
- [x] `rg --pcre2 -n "\bcode-cli\b(?! AI Coding Agent CLI|-AI-Coding-Agent-CLI)" README.md docs src crates Cargo.toml AGENTS.md`

### Session End
- [x] Branding item #3 is resolved for current user-facing source/docs surfaces.
- [x] Release build succeeds.

---

## [2026-05-02] Session #39 - Release Readiness Findings Verification

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #38 remaining release-readiness findings.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Verify five reported release-readiness findings against the current working tree.
- Re-check that risky wildcard CORS `Any` usage is still absent from server code/docs.

### Findings
- [x] Confirmed `code-cli install` is a developer/source-build flow: it finds a repo checkout, runs `cargo build --release`, and copies the binary to `~/.cargo/bin`.
- [x] Confirmed install output still says `code-cli` can run from anywhere without checking whether `~/.cargo/bin` is on `PATH`.
- [x] Confirmed product naming is mixed across user-facing code and docs: `HaiferCode`, `code-cli`, `code-cli`, and generic `AI Coding Agent CLI`.
- [x] Confirmed release hygiene risk: current `git status --short` has 133 entries, including 94 tracked modifications/additions and 39 untracked paths.
- [x] Confirmed 13 Rust files currently exceed the 500-line maintainability target.
- [x] Confirmed no risky wildcard CORS `Any` usage was found in `crates/code-cli-server` or `docs`; docs describe localhost-only CORS origins.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] All five reported findings are valid against the current working tree, with the install finding clarified as source-build/developer-oriented rather than a packaged end-user installer.
- [x] Release build succeeds.

---

## [2026-05-02] Session #38 - Local CLI Product Readiness Check

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining local-CLI readiness themes.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Re-evaluate the product as an installable local CLI, not a central server/SaaS.
- Check install, first-run setup, local safety, docs, release hygiene, and CLI help alignment.

### Completed
- [x] Inspected CLI help, version output, install command help, setup wizard, and installer implementation.
- [x] Checked README/docs alignment for local installation and first-run setup.
- [x] Re-scored the product for an installable local CLI rather than a central server/SaaS.
- [x] Confirmed the earlier `Any` CORS wildcard risk is gone from server code/docs.

### Findings
- [x] Core build quality is healthy: check, fmt, clippy, tests, and release build all pass.
- [x] Local-first assumption lowers API-server exposure risk, as long as `serve` remains optional and bound to localhost by default.
- [ ] Installer is still developer-oriented: `code-cli install` requires a repo checkout plus Rust/MSVC and builds from source.
- [ ] The installer does not verify that `~/.cargo/bin` is actually on PATH after copying the binary.
- [ ] Branding remains inconsistent across user-facing surfaces: `HaiferCode`, `code-cli`, `code-cli`, and generic help text.
- [ ] Release hygiene remains a risk because the working tree is heavily dirty/untracked from ongoing development.
- [ ] Several Rust files still exceed the 500-line maintainability target and need later module splitting.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo run -- --help`
- [x] `cargo run -- install --help`
- [x] `cargo run -- --version`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Current local-CLI readiness score: 82/100.
- [x] Release build succeeds.

---

## [2026-05-02] Session #37 - CORS Any Removal

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #36 remaining caveat.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Check `any` usage and fix risky uses.
- Distinguish normal Rust iterator `.any()` from security-sensitive wildcard `Any`.

### Completed
- [x] Confirmed normal Rust `.any()` iterator usage is not the risk.
- [x] Removed `tower_http::cors::Any` from the API server.
- [x] Replaced wildcard origin/method/header CORS with localhost-only origins and explicit methods/headers.
- [x] Added regression coverage for allowed localhost origins and rejected lookalike/external origins.
- [x] Updated API docs to stop advertising wildcard CORS.

### Changed Files
```
crates/code-cli-server/src/lib.rs
crates/code-cli-server/src/tests.rs
docs/API.md
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-server`
- [x] `cargo test -p code-cli-server cors`
- [x] `cargo test -p code-cli-server`
- [x] `cargo clippy -p code-cli-server --all-targets -- -D warnings`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Wildcard CORS `Any` usage is removed from server code and docs.
- [x] Release build succeeds.

---

## [2026-05-02] Session #36 - Bash Process Tree Termination

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #35 remaining Bash process-tree limitation.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Extend Bash timeout/output-cap cleanup from the shell child to the process tree.
- Keep Bash files below the 500-line maintainability threshold.

### Completed
- [x] Moved Bash process runner internals into `crates/code-cli-tools/src/bash/runner.rs`.
- [x] Kept Bash files below the 500-line threshold (`bash.rs` 159 lines, `runner.rs` 491 lines).
- [x] Replaced the outer timeout wrapper with runner-owned timeout handling so cleanup can run before returning.
- [x] Added process-tree termination for timeout and output-cap paths.
- [x] On Windows, cleanup uses `taskkill /PID <pid> /T /F` with `start_kill()` fallback.
- [x] On Unix, cleanup starts the shell in a new process group and kills that group.
- [x] Added regression coverage for timeout cleanup, output cap cleanup, and background child marker leakage.

### Changed Files
```
crates/code-cli-tools/src/bash.rs
crates/code-cli-tools/src/bash/runner.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-tools`
- [x] `cargo test -p code-cli-tools bash`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Bash timeout/output-cap cleanup now targets the process tree instead of only the shell child.
- [x] Release build succeeds.

---

## [2026-05-02] Session #35 - Bash Output Cap

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #34 remaining risk list.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix the Bash tool's unbounded stdout/stderr capture risk.
- Keep the change scoped to Bash execution behavior and tests.

### Completed
- [x] Replaced `Command::output()` with stdout/stderr pipe collection.
- [x] Added a shared 256KiB output budget across stdout and stderr.
- [x] Terminate the child process when the output budget is reached.
- [x] Return a tool error with the captured partial output and an explicit cap notice when output is truncated.
- [x] Added regression coverage for capped Bash output.

### Changed Files
```
crates/code-cli-tools/src/bash.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-tools`
- [x] `cargo test -p code-cli-tools bash`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Bash can no longer accumulate unbounded stdout/stderr in memory.
- [x] Release build succeeds.

---

## [2026-05-02] Session #34 - API Contract Hardening

### Session Start
- [x] Continued from Session #33 product audit findings.
- [x] Preserved existing dirty worktree changes.
- [x] Focused on the highest-impact API/server contract drift.

### Scope
- Make documented session REST/SSE and WebSocket routes real.
- Fix server session ID consistency for in-memory engines.
- Add WebSocket permission request/response flow.
- Bring user-facing API docs and small CLI docs back in line with implementation.

### Completed
- [x] Added documented `POST /api/sessions/{id}/messages` SSE route.
- [x] Added documented `GET /api/sessions/{id}/ws` WebSocket route while keeping legacy `/api/ws`.
- [x] Changed health response to JSON `{ "status": "ok" }`.
- [x] Changed session creation response to include both `id` and legacy `session_id`.
- [x] Made server-created engines use the requested session ID internally.
- [x] Made `GET /api/sessions/{id}` report in-memory unsaved sessions, not only disk sessions.
- [x] Made session listing include unsaved in-memory sessions alongside disk sessions.
- [x] Restored saved session messages when a saved session ID is first used by the server engine pool.
- [x] Added WebSocket `permission_required` event forwarding and `permission_response` handling.
- [x] Made REST/SSE permission prompts explicit one-way `permission_required` events followed by deny, because SSE cannot carry client approval back.
- [x] Split server SSE and test code so `code-cli-server` Rust files stay under the 500-line maintainability threshold.
- [x] Updated API docs for bind address, session routes, SSE event shape, WebSocket permission flow, and session pool behavior.
- [x] Fixed smaller docs/help drift: README install script reference, `/locale` vs `/language`, custom provider help text, and nonexistent `code-cli config --reset` advice.

### Changed Files
```
crates/code-cli-server/Cargo.toml
crates/code-cli-server/src/lib.rs
crates/code-cli-server/src/sse.rs
crates/code-cli-server/src/ws.rs
crates/code-cli-server/src/tests.rs
crates/code-cli-server/src/ws/tests.rs
crates/code-cli-core/src/provider_factory.rs
src/main.rs
docs/API.md
docs/USAGE.md
README.md
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-server`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Highest-impact API contract mismatch is fixed.
- [x] Server WebSocket permission approval is now covered by regression tests.
- [x] Release build succeeds.

---

## [2026-05-02] Session #33 - Product Problem Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining follow-up themes from recent sessions.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Analyze the current product and repository state.
- Identify product, architecture, maintainability, reliability, and release-readiness problems.
- Provide a practical score with prioritized findings.

### Notes
- Worktree was already broadly modified at session start; analysis is based on the current working tree without reverting unrelated changes.

### Analysis Summary
- [x] Verified baseline quality gates: fmt, check, clippy, test, and release build all pass.
- [x] Reviewed product documentation, CLI entrypoint, setup flow, server API, WebSocket path, engine turn loop, provider boundaries, tool safety limits, and CI/maintainability gates.
- [x] Found the highest product risk in API/server contract drift: documented REST/SSE/WebSocket endpoints do not match the implemented routes and schemas.
- [x] Found API session lifecycle inconsistency: in-memory sessions created by REST are not immediately readable through the documented session lookup path until saved to disk.
- [x] Found API permission workflow gap: REST and WebSocket drop permission receivers, while docs advertise a WebSocket permission response message that is not implemented.
- [x] Found release-readiness risk from a very large dirty worktree and line-ending churn warnings.
- [x] Found maintainability risk from many tracked Rust files above the 500-line project threshold, including one tracked file above the 800-line hard threshold used by the new file-size workflow.

### Main Findings
- Critical: API documentation and implementation are materially out of sync (`/api/sessions/:id/messages`, `/api/sessions/:id/ws`, health response shape, session create response field, permission response support).
- High: API server is local by default but has no auth and permissive CORS; binding to a non-local address exposes a powerful coding-agent surface.
- High: REST/WebSocket surfaces cannot complete interactive tool approval, so common coding-agent actions silently fail unless the server is configured with broad auto-approval.
- Medium-high: repository release state is not clean; the current working tree contains broad tracked edits and many untracked modules/workflows.
- Medium-high: maintainability budget is still exceeded by large TUI/tool/core files; file-size CI would hard-fail if the new workflow is included with the current tracked `render/overlays.rs`.
- Medium: Bash captures full stdout/stderr with no output cap, unlike WebFetch/FileRead/Edit safety caps.
- Medium: user-facing docs and help have smaller drift: missing `scripts/install.sh`, nonexistent `code-cli config --reset`, `/locale` docs vs actual `/language`, and custom provider omitted from CLI help text.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Score
- Overall current product score: 68/100.
- Rationale: the Rust core is compiling cleanly and has meaningful tests, but the product is not release-polished because the API contract, server permission flow, release hygiene, and maintainability budget still have real user-facing risk.

### Session End
- [x] Product problem audit completed.
- [x] Findings and score recorded.
- [x] Release build succeeds.

---

## [2026-05-01] Session #32 - Context Management Follow-up

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #31 remaining follow-up.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Prevent compaction summary requests from overflowing on very large text turns.
- Make the TUI context meter reflect current retained request context.
- Restore session metadata more fully when loading saved sessions.

### Completed
- [x] Added budget-aware compaction summary prompt construction so large text blocks are truncated before the summarizer request is sent.
- [x] Clamped compaction summarizer output tokens with the same safe max-output budget logic used by normal requests.
- [x] Added `Engine::try_context_usage()` so UI code can estimate current retained context from messages, system prompt, and tool schemas.
- [x] Changed the TUI `ctx:%` status segment from cumulative billed tokens to current retained context usage.
- [x] Added `SessionLoadReport` and restored safe session metadata on load: session id, cwd, and saved model when provider matches.
- [x] Added provider/model mismatch reporting for session loads so incompatible saved sessions do not silently switch unsafe state.
- [x] Added regression tests for summary prompt budgeting, retained context reporting, session metadata restore, status formatting, and session metadata messaging.

### Changed Files
```
crates/code-cli-core/src/compaction.rs
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/tests.rs
crates/code-cli-tui/src/render/status.rs
crates/code-cli-tui/src/actions/pending.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-core`
- [x] `cargo check -p code-cli-tui`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core summary_prompt_respects_budget_for_large_text_blocks`
- [x] `cargo test -p code-cli-core load_session_`
- [x] `cargo test -p code-cli-core try_context_usage_reports_retained_message_context`
- [x] `cargo test -p code-cli-core compaction`
- [x] `cargo test -p code-cli-core engine::tests`
- [x] `cargo test -p code-cli-tui context_percent_formats_retained_context_ratio`
- [x] `cargo test -p code-cli-tui session_load_metadata_message_reports_changes`
- [x] `cargo test -p code-cli-tui status`
- [x] `cargo test -p code-cli-tui pending`
- [x] `cargo clippy -p code-cli-core --all-targets -- -D warnings`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] Session #31 remaining context-management follow-up is implemented.
- [x] Full workspace clippy passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #31 - Context Management Hardening

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and Session #30 audit findings.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix the highest-impact context-management defects from Session #30.
- Map real provider context overflow errors to `PromptTooLong`.
- Add request-level context budget accounting.
- Serialize per-engine turn execution to prevent shared-history overwrite.

### Completed
- [x] Added provider-level context overflow classification so OpenAI/Anthropic context-length API errors become `ProviderError::PromptTooLong`.
- [x] Added `code-cli-core::context_budget` for request-level token estimates that include system prompt text, tool schemas, message bodies, and request overhead.
- [x] Clamped invalid provider max-output budgets through `safe_max_output_tokens()` before building completion requests.
- [x] Changed automatic near-limit compaction checks to estimate the actual request shape instead of message bodies only.
- [x] Added a per-engine async turn lock so concurrent submits on one engine cannot overwrite shared message history.
- [x] Added focused tests for prompt-too-long detection, request budget accounting, and concurrent submit preservation.

### Changed Files
```
crates/code-cli-provider/src/types.rs
crates/code-cli-provider/src/openai.rs
crates/code-cli-provider/src/anthropic.rs
crates/code-cli-core/src/context_budget.rs
crates/code-cli-core/src/lib.rs
crates/code-cli-core/src/compaction.rs
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/query/auto_compact.rs
crates/code-cli-core/src/query/request.rs
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-provider`
- [x] `cargo check -p code-cli-core`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-provider prompt_too_long_detection`
- [x] `cargo test -p code-cli-core context_budget`
- [x] `cargo test -p code-cli-core concurrent_submits_preserve_both_user_turns`
- [x] `cargo test -p code-cli-core compaction`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] `cargo clippy -p code-cli-core --all-targets -- -D warnings`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo build --release`

### Remaining Follow-up
- [ ] Add pre-trimming or chunked summarization so compaction summary requests cannot overflow on very large text turns.
- [ ] Make the TUI context meter display current retained request context instead of cumulative billed tokens.
- [ ] Restore/load session metadata more fully, especially engine session ID and provider/model/cwd mismatch handling.

### Session End
- [x] Highest-impact context-management hardening is implemented.
- [x] Full workspace quality gates pass.
- [x] Release build succeeds.

---

## [2026-05-01] Session #30 - Context Management Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining maintainability follow-up.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Analyze context management in the project.
- Identify design and behavior risks in compaction, prompt/history handling, and session context flow.
- Produce a pragmatic score with prioritized findings.

### Analysis Summary
- [x] Confirmed baseline `cargo check --workspace` succeeds.
- [x] Reviewed context construction in `engine`, `query`, `compaction`, `mentions`, `wiki`, provider limit logic, TUI status display, and session save/load flow.
- [x] Confirmed targeted compaction regression tests pass.
- [x] Found that compaction/token-budget logic estimates message bodies only, not the actual full provider request.
- [x] Found that `ProviderError::PromptTooLong` recovery is effectively unreachable in real providers because API 4xx bodies are mapped to generic API errors.
- [x] Found concurrent `Engine::submit*` calls can overwrite shared message history with stale turn snapshots.
- [x] Found server/TUI session context metadata gaps around engine session IDs and loaded session metadata.

### Main Findings
- High: request budget accounting excludes system prompt, tool schemas, skill catalog/active skill bodies, hook context, wiki context, and mention context.
- High: PromptTooLong recovery is implemented and tested with fake providers, but current OpenAI/Anthropic providers do not map context-length API errors to `PromptTooLong`.
- High: server concurrent submits on the same engine can lose context because each spawned turn writes its cloned message vector back wholesale.
- Medium-high: compaction summary requests can themselves exceed context because full text blocks are placed into one summary prompt before any pre-trimming/chunking.
- Medium: model limit tables can produce invalid budgets, notably plain `gpt-4` with an 8,192-token context and default 16,384 max output.
- Medium: TUI `ctx:%` shows cumulative billed tokens instead of current retained context, so compaction does not make the meter truthful.
- Medium: session save/load stores messages but does not fully restore or align engine session metadata.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core compaction`
- [x] `cargo build --release`

### Score
- Context management score: 72/100.
- Rationale: the architecture has the right components, but full-request budgeting, real provider overflow recovery, concurrent turn serialization, and session identity handling need fixes before this is production-solid.

### Session End
- [x] Context-management audit completed.
- [x] Findings and score recorded for follow-up implementation.
- [x] Release build succeeds.

---

## [2026-05-01] Session #29 - MCP UI Direction Pivot

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and MCP UI follow-up context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Re-evaluate whether MCP presets are worth adding.
- Stop preset work before implementation.
- Keep MCP setup focused on custom command entry, parsing, preview, and connection diagnostics.

### Completed
- [x] Decided not to add built-in MCP presets for now.
- [x] Preserved the existing custom-command-only MCP manager direction.
- [x] No production code changed in this pivot.

### Changed Files
```
WORKLOG.md
```

### Session End
- [x] Preset implementation was not started.
- [x] Next MCP UI work should improve custom command ergonomics and diagnostics, not template catalogs.

---

## [2026-05-01] Session #28 - MCP Custom Command UI

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and MCP UI planning context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Implement the first ergonomic MCP UI slice.
- Add a custom-command flow that parses pasted commands into command/args before saving.
- Reuse existing TUI picker/overlay patterns and runtime MCP connection path.

### Completed
- [x] Changed `/mcp` with no arguments to open an MCP manager overlay instead of printing only the text list.
- [x] Added MCP dashboard overlay with configured server list, selected-server details, reload/test, remove confirmation, and add-custom entry point.
- [x] Added custom-command wizard: server name step, pasted command step, parsed preview step, then existing MCP connect-and-save path.
- [x] Added shared MCP command-line parsing so quoted Windows paths are split correctly into `command` and `args`.
- [x] Kept legacy slash commands intact: `/mcp list`, `/mcp add`, `/mcp edit`, `/mcp remove`, and `/mcp reload`.
- [x] Updated command palette/help text so `/mcp` is treated as an interactive manager command.

### Changed Files
```
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/commands/mcp.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/event/keys/mcp_ui.rs
crates/code-cli-tui/src/event/keys/mod.rs
crates/code-cli-tui/src/event/mod.rs
crates/code-cli-tui/src/event/mouse.rs
crates/code-cli-tui/src/i18n.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/mcp_config.rs
crates/code-cli-tui/src/mcp_ui.rs
crates/code-cli-tui/src/render/mcp_ui.rs
crates/code-cli-tui/src/render/mod.rs
crates/code-cli-tui/src/render/overlays.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo check -p code-cli-tui`
- [x] `cargo test -p code-cli-tui mcp`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Session End
- [x] MCP custom-command UI is implemented as the first ergonomic MCP manager slice.
- [x] Full quality gate passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #27 - MCP UI Ergonomics Planning

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and MCP-related previous work.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Discuss practical ideas for making MCP configuration easier from the TUI.
- Prefer a guided configuration flow over requiring users to memorize `/mcp add/edit` syntax.

### Completed
- [x] Reviewed current MCP command flow: `/mcp list/add/edit/remove/reload`.
- [x] Reviewed runtime MCP add/edit/remove/reload actions and config persistence behavior.
- [x] Identified a low-risk UI direction: MCP dashboard, guided add/edit wizard, presets, import, and connection diagnostics.

### Changed Files
```
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] No production code changed.
- [x] Release build succeeds.
- [x] Next implementation can start from the existing TUI picker/overlay pattern.

---

## [2026-05-01] Session #26 - Engine Module Split Follow-up

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining maintainability follow-up.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Continue splitting files over the 500-line project warning threshold.
- Split `code-cli-core/src/engine.rs` into focused child modules.
- Preserve engine behavior while moving prompt construction and engine tests.

### Completed
- [x] Moved system prompt construction from `code-cli-core/src/engine.rs` into `code-cli-core/src/engine/prompt.rs`.
- [x] Split prompt construction into smaller helpers for AGENTS.md loading, git context, shell detection, and language instruction.
- [x] Moved engine unit tests into `code-cli-core/src/engine/tests.rs`.
- [x] Reduced `code-cli-core/src/engine.rs` from 684 lines to 457 lines.
- [x] Kept new child modules below the 500-line project warning threshold (`prompt.rs` 160 lines, `tests.rs` 93 lines).
- [x] Preserved engine prompt enrichment and cancellation regression coverage after the split.

### Changed Files
```
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/engine/prompt.rs
crates/code-cli-core/src/engine/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core engine::tests`
- [x] `cargo check -p code-cli-core`
- [x] `cargo fmt --all`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Remaining Follow-up
- [ ] Continue splitting other files over the 500-line project warning threshold.
- [ ] Continue reducing long functions over the 40-line project warning threshold in older modules.
- [ ] Consider adding direct prompt-builder unit tests now that prompt construction is isolated.

### Session End
- [x] Engine prompt construction is isolated in its own module.
- [x] Engine file length is below the project warning threshold.
- [x] Full quality gate passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #25 - Server Module Split Follow-up

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining maintainability follow-up.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Continue remaining Session #24 follow-up.
- Split `code-cli-server/src/lib.rs` below the 500-line warning threshold.
- Make WebSocket engine cwd handling consistent with server state.

### Completed
- [x] Moved WebSocket request handling, event forwarding, protocol structs, and fake-provider tests from `code-cli-server/src/lib.rs` into `code-cli-server/src/ws.rs`.
- [x] Reduced `code-cli-server/src/lib.rs` from 732 lines to 299 lines.
- [x] Kept new `code-cli-server/src/ws.rs` at 453 lines, below the 500-line project warning threshold.
- [x] Changed WebSocket engine creation to use `ServerState.cwd`, matching REST session engine creation.
- [x] Preserved existing WebSocket submit/cancel behavior and test coverage after the split.

### Changed Files
```
crates/code-cli-server/src/lib.rs
crates/code-cli-server/src/ws.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-server websocket`
- [x] `cargo check -p code-cli-server`
- [x] `cargo fmt --all`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Remaining Follow-up
- [ ] Continue splitting other files over the 500-line project warning threshold.
- [ ] Continue reducing long functions over the 40-line project warning threshold in older modules.

### Session End
- [x] Server WebSocket code is isolated in its own module.
- [x] Server module file lengths are below the project warning threshold.
- [x] Full quality gate passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #24 - Remaining Audit Follow-up

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and remaining audit follow-up.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Continue remaining audit follow-up from Session #23.
- Fix skill collision determinism.
- Preserve prompt enrichment when rebuilding runtime prompt state.
- Add server WebSocket integration coverage for submit/cancel behavior.

### Completed
- [x] Made skill registry iteration deterministic by storing loaded skills in `BTreeMap`.
- [x] Made same-directory skill name collisions deterministic by sorting candidate skill paths before insertion.
- [x] Added `SkillRegistry::load_paths()` so tests can isolate project/global skill load order without depending on the developer home directory.
- [x] Added regression tests for path-order collision behavior and trigger match ordering.
- [x] Preserved runtime prompt enrichment across `rebuild_system_prompt()` calls by storing enrichment separately and re-appending it during rebuild.
- [x] Added a regression test proving enrichment survives a language-change rebuild.
- [x] Added real WebSocket submit/cancel coverage using an axum test server and tungstenite client with fake providers.
- [x] Added test-only `async-trait` dependency for `code-cli-server` provider fakes.

### Changed Files
```
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/skills.rs
crates/code-cli-server/Cargo.toml
crates/code-cli-server/src/lib.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core skills::tests`
- [x] `cargo test -p code-cli-core rebuild_system_prompt_preserves_enrichment`
- [x] `cargo test -p code-cli-server websocket`
- [x] `cargo fmt --all`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Remaining Follow-up
- [ ] Continue splitting files over the 500-line project warning threshold.
- [ ] Continue reducing long functions over the 40-line project warning threshold in older modules.
- [ ] Review whether WebSocket engines should use `ServerState.cwd` instead of `std::env::current_dir()` for consistency with REST sessions.

### Session End
- [x] Session #23 remaining audit follow-up items are completed except broad maintainability refactors.
- [x] Full quality gate passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #23 - Audit Fix Follow-through

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and audit findings.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Continue from the full repository audit.
- Fix the highest-impact behavior defects first.
- Reduce selected maintainability debt without broad unrelated refactors.

### Completed
- [x] Implemented real WebSocket cancel handling in `code-cli-server`.
- [x] Reworked WebSocket handling so socket input and turn event forwarding can run concurrently.
- [x] Dropped unused server permission receivers immediately so REST/WS requests do not hang waiting for an approval UI that does not exist.
- [x] Added PreToolUse `decision: "approve"` execution behavior via per-call pre-approval.
- [x] Kept disabled-tool and active-skill checks ahead of hook pre-approval.
- [x] Tightened hook matcher regex behavior to full tool-name matching instead of accidental substring matching.
- [x] Changed hook stdin write failure from ignored error to surfaced hook execution failure.
- [x] Split `code-cli-tools::orchestration::run_tool_calls_with_permission` into focused helpers.
- [x] Kept newly changed server/tool orchestration production functions below the 40-line warning threshold, except pre-existing server `run`.

### Changed Files
```
crates/code-cli-core/src/hooks.rs
crates/code-cli-core/src/query/stream.rs
crates/code-cli-core/src/query/tool_flow.rs
crates/code-cli-server/src/lib.rs
crates/code-cli-tools/src/orchestration.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core hooks::tests`
- [x] `cargo test -p code-cli-tools orchestration::tests`
- [x] `cargo check -p code-cli-server`
- [x] `cargo fmt --all`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Remaining Follow-up
- [ ] Skill name collision determinism.
- [ ] `rebuild_system_prompt` git enrichment preservation.
- [ ] More server WebSocket integration tests with a fake provider/client.
- [ ] Continue splitting large files over 500 lines.

### Session End
- [x] Highest-impact behavior defects from the audit follow-up are fixed.
- [x] Full quality gate passes.
- [x] Release build succeeds.

---

## [2026-05-01] Session #22 - Repository Audit and Score

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items and remaining audit references.
- [x] Checked existing dirty worktree before analysis.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Perform an overall repository analysis.
- Identify current architecture, quality, testing, and maintainability risks.
- Produce a pragmatic score with prioritized findings.

### Analysis Summary
- [x] Current quality gate is green: fmt, check, clippy, and workspace tests passed.
- [x] Release build succeeded.
- [x] Workspace has broad unit/integration coverage across core, provider, tools, TUI, and MCP.
- [x] Found 15 Rust files over the 500-line project warning threshold.
- [x] Found roughly 85 functions over the 40-line project warning threshold by brace-count heuristic.
- [x] Confirmed known server WebSocket cancel path is still a TODO.
- [x] Confirmed PreToolUse `decision: "approve"` is documented but does not bypass normal permission gating.

### Main Findings
- Overall state is technically healthy enough to build and test, but not yet clean enough to call production-polished.
- Highest maintainability risk is orchestration/UI/provider code concentrated in large files and long functions.
- Highest behavior risk is incomplete cancellation semantics in the server WebSocket path.
- Hook behavior needs another pass: matcher semantics, ignored stdin write errors, and `approve` behavior are still ambiguous.
- The repository is currently heavily dirty/uncommitted; do not mix this audit with unrelated cleanup or reverts.

### Verification
- [x] `cargo check --workspace`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Score
- Current pragmatic score: 86/100.
- Rationale: strong architecture and green gates, but large-module debt and a few real behavior gaps prevent a 90+ score.

### Session End
- [x] Audit completed.
- [x] Findings recorded for the next session.
- [x] Release build succeeds.

---

## [2026-05-01] Session #21 - TUI MCP Management

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Ran `cargo check --workspace` successfully.
- [x] Confirmed current MCP flow: config-only startup registration, no TUI add/edit/delete yet.

### Scope
- Add TUI support for MCP server list/add/edit/remove/reload.
- Make MCP tool registration update at runtime instead of requiring restart.
- Preserve existing config format in `~/.code-cli/config.toml`.

### Completed
- [x] Added `/mcp` slash command with `list`, `add`, `edit`, `remove`/`delete`, and `reload`.
- [x] Added runtime MCP manager that owns connected clients and can reconnect/shutdown servers without restarting code-cli.
- [x] Made `ToolRegistry` runtime-updatable with MCP server-scoped unregister support.
- [x] Startup MCP loading now uses the same runtime manager as TUI reload/add/edit.
- [x] TUI MCP operations run in the existing background-task channel so slow server startup does not block rendering.
- [x] Successful add/edit/remove persists the updated `~/.code-cli/config.toml`; failed add/edit leaves config unchanged.
- [x] Split MCP background handlers into `actions/mcp.rs` to keep `actions/pending.rs` below the 500-line threshold.

### Commands
```
/mcp list
/mcp add <name> <command> [args...]
/mcp edit <name> <command> [args...]
/mcp remove <name>
/mcp reload [name]
```

Example:
```
/mcp add filesystem npx.cmd -y @modelcontextprotocol/server-filesystem C:/repo
```

### Changed Files
```
src/main.rs
crates/code-cli-tools/src/lib.rs
crates/code-cli-tools/src/registry.rs
crates/code-cli-tools/src/mcp_runtime.rs
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/actions/mod.rs
crates/code-cli-tui/src/actions/mcp.rs
crates/code-cli-tui/src/actions/pending.rs
crates/code-cli-tui/src/actions/polling.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/mcp.rs
crates/code-cli-tui/src/i18n.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tools registry`
- [x] `cargo test -p code-cli-tui mcp`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] TUI MCP add/edit/remove/list/reload implemented.
- [x] Runtime registry updates work without restart.
- [x] Full workspace tests pass.
- [x] Release build succeeds.

---

## [2026-05-01] Session #20 - Audit Defect Fixes

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and known issue references.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix the highest-impact defects from the latest HaiferCode feature/UI audit.
- Start with the top 5: PromptTooLong recovery, side panel threshold, cancellation cleanup, skill tool whitelist enforcement, and Up-key history/scroll behavior.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Fixed PromptTooLong recovery for the single-large-tool-output case by trimming oversized text/tool-result blocks after summary compaction.
- [x] Added regression coverage for trimming one giant tool result back under budget.
- [x] Prevented `MaxTokens`-truncated tool calls from being executed or persisted as assistant `tool_use` blocks.
- [x] Added regression coverage proving a partial max-token tool call resumes instead of executing.
- [x] Cleaned cancelled user-only turns from shared engine history while preserving turns that already have assistant/tool content.
- [x] Added active skill `tools:` whitelist enforcement in both request construction and tool execution.
- [x] Added `ToolContext.allowed_tools` and filtered provider-visible tool definitions with the active skill whitelist.
- [x] Added execution-layer regression coverage for blocked unlisted tools.
- [x] Lowered side-panel visibility threshold from 132 columns to 100 columns and adjusted minimum message/panel widths.
- [x] Split Up/Down behavior: plain Up/Down scrolls messages; Alt+Up/Alt+Down navigates input history.
- [x] Fixed streaming `[tool-summary]` raw marker flash by rendering the marker in the streaming renderer.
- [x] Enabled MCP observer-driven auto-restart on real server crash while keeping explicit shutdown terminal.
- [x] Corrected user-facing brand strings to `code-cli` (not `HaiferCode`) across TUI/runtime prompts and tests.
- [x] Added display-only Codex CLI tool telemetry parsing so managed CLI file/command activity can appear in the TUI workspace panel.
- [x] Added provider stream events for external tool start/result without persisting them as assistant `tool_use` blocks or executing them through code-cli.
- [x] Added Codex JSON parser coverage for command begin/end events, completed command items, and normal assistant message items.
- [x] Added Claude CLI tool telemetry parsing so `tool_use` / `tool_result` stream-json blocks are display-only and never re-enter code-cli tool execution.
- [x] Added Gemini CLI function-call/function-response telemetry parsing for workspace panel visibility.
- [x] Split managed CLI telemetry by provider (`telemetry_claude.rs`, `telemetry_codex.rs`, `telemetry_gemini.rs`) with shared state/value helpers.
- [x] Audited API provider paths after CLI telemetry work.
- [x] Fixed Anthropic API SSE tool parsing to track tool input by `content_block` index instead of one global active tool buffer.
- [x] Fixed Gemini API mode default OpenAI-compatible base URL and OpenAI-compatible chat-completions URL construction.
- [x] Added TUI `@` mention picker for project file/directory autocomplete in normal and streaming input modes.
- [x] Added core `@path` mention context injection so TUI, `--print`, REST, and WebSocket requests share the same behavior.
- [x] Mention context is per-turn system context only, with project-root containment checks, binary-file skipping, file/total budgets, and directory listings.

### Changed Files
```
crates/code-cli-core/src/agent_tool.rs
crates/code-cli-core/src/compaction.rs
crates/code-cli-core/src/config.rs
crates/code-cli-core/src/cron.rs
crates/code-cli-core/src/engine.rs
crates/code-cli-core/src/hooks.rs
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/query/request.rs
crates/code-cli-core/src/query/tests.rs
crates/code-cli-core/src/query/tool_flow.rs
crates/code-cli-core/src/setup.rs
crates/code-cli-core/src/swarm.rs
crates/code-cli-mcp/src/io.rs
crates/code-cli-tools/src/orchestration.rs
crates/code-cli-tools/src/registry.rs
crates/code-cli-tools/src/traits.rs
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/commands/init.rs
crates/code-cli-tui/src/commands/mod.rs
crates/code-cli-tui/src/commands/session.rs
crates/code-cli-tui/src/event/keys/normal.rs
crates/code-cli-tui/src/i18n.rs
crates/code-cli-tui/src/render/messages.rs
crates/code-cli-tui/src/render/mod.rs
crates/code-cli-tui/src/render/overlays.rs
crates/code-cli-tui/src/render/streaming.rs
src/main.rs
WORKLOG.md
```

### Additional Changed Files
```
crates/code-cli-provider/src/types.rs
crates/code-cli-provider/src/cli_provider/parser.rs
crates/code-cli-provider/src/cli_provider/runtime.rs
crates/code-cli-provider/src/cli_provider/telemetry.rs
crates/code-cli-provider/src/cli_provider/telemetry_claude.rs
crates/code-cli-provider/src/cli_provider/telemetry_codex.rs
crates/code-cli-provider/src/cli_provider/telemetry_gemini.rs
crates/code-cli-provider/src/cli_provider/telemetry_value.rs
crates/code-cli-provider/src/cli_provider/tests.rs
crates/code-cli-provider/src/streaming.rs
crates/code-cli-provider/src/openai.rs
crates/code-cli-provider/src/anthropic.rs
crates/code-cli-core/src/provider_factory.rs
crates/code-cli-core/src/query/stream.rs
crates/code-cli-core/src/mentions.rs
crates/code-cli-tui/src/mention.rs
crates/code-cli-tui/src/event/keys/picker.rs
crates/code-cli-tui/src/event/keys/streaming.rs
crates/code-cli-tui/src/event/picker.rs
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core compaction::tests::trim_messages_to_token_budget_truncates_single_large_tool_result`
- [x] `cargo test -p code-cli-core query::tests::max_tokens_tool_call_is_not_executed_or_persisted`
- [x] `cargo test -p code-cli-core engine::tests::cancelled_user_only_turn_is_removed`
- [x] `cargo test -p code-cli-tools orchestration::tests::active_skill_whitelist_blocks_unlisted_tool`
- [x] `cargo test -p code-cli-mcp --test integration auto_restart_recovers_after_server_crash`
- [x] `cargo test --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo build --release`
- [x] `cargo test -p code-cli-provider cli_provider`
- [x] `cargo test --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo build --release`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] `cargo clippy -p code-cli-core --all-targets -- -D warnings`
- [x] `cargo test -p code-cli-provider streaming::tests::tool_input_is_tracked_by_content_block_index`
- [x] `cargo test -p code-cli-provider openai::tests::chat_completions_url`
- [x] `cargo test -p code-cli-core mentions`
- [x] `cargo test -p code-cli-tui mention`
- [x] `cargo clippy -p code-cli-core -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] File length check: `parser.rs=264`, `telemetry.rs=116`, `telemetry_claude.rs=46`, `telemetry_codex.rs=101`, `telemetry_gemini.rs=82`, `telemetry_value.rs=313`

### Remaining Audit Items
- [ ] Hook matcher regex anchoring and stdin write-failure handling.
- [ ] PreToolUse `decision: "approve"` behavior.
- [ ] Skill name collision determinism.
- [ ] `rebuild_system_prompt` git enrichment preservation.
- [ ] Additional UI polish items: notice overlap, permission dialog height cleanup, slash menu scroll indicator, IME cursor safety.
- [ ] Provider integration, code-cli-tools, and slash command follow-up audit still needed.

### Session End
- [x] Top-priority feature/UI audit defects fixed.
- [x] `@` mention feature implemented for TUI and core/API paths.
- [x] Full workspace tests pass.
- [x] Release build succeeds.

---

## [2026-05-01] Session #19 - MCP and CLI Provider Module Split

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix `crates/code-cli-mcp/src/lib.rs` file-length rule violation first.
- Then fix `crates/code-cli-provider/src/cli_provider.rs` file-length rule violation.
- Preserve public APIs and runtime behavior while splitting modules.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Split `code-cli-mcp/src/lib.rs` into focused modules:
  - `client.rs`
  - `config.rs`
  - `error.rs`
  - `io.rs`
  - `lifecycle.rs`
  - `pending.rs`
  - `tests.rs`
  - `types.rs`
- [x] Reduced `crates/code-cli-mcp/src/lib.rs` from 966 lines to 18 lines.
- [x] Kept every `code-cli-mcp/src/*.rs` file below the 500-line file threshold.
- [x] Preserved the public MCP API through facade re-exports from `lib.rs`.
- [x] Restored the MCP request channel shape to `Result<Value, JsonRpcError>` so JSON-RPC server errors remain distinct from transport errors.
- [x] Fixed abandoned-request cancellation to use JSON-RPC `"2.0"` instead of the MCP protocol version.
- [x] Split `crates/code-cli-provider/src/cli_provider.rs` into focused modules:
  - `cli_provider/config.rs`
  - `cli_provider/command.rs`
  - `cli_provider/limits.rs`
  - `cli_provider/parser.rs`
  - `cli_provider/runtime.rs`
  - `cli_provider/tests.rs`
- [x] Reduced `crates/code-cli-provider/src/cli_provider.rs` from 846 lines to 119 lines.
- [x] Kept every new `cli_provider/*` module below the 500-line file threshold.
- [x] Split CLI stream runtime helpers so new/changed production functions stay below the 40-line warning threshold.
- [x] Replaced unsafe byte slicing in CLI log previews with character-safe truncation.

### File Lengths
```
crates/code-cli-mcp/src/lib.rs=18
crates/code-cli-mcp/src/client.rs=273
crates/code-cli-mcp/src/config.rs=24
crates/code-cli-mcp/src/error.rs=42
crates/code-cli-mcp/src/io.rs=140
crates/code-cli-mcp/src/lifecycle.rs=190
crates/code-cli-mcp/src/pending.rs=54
crates/code-cli-mcp/src/tests.rs=66
crates/code-cli-mcp/src/types.rs=420

crates/code-cli-provider/src/cli_provider.rs=119
crates/code-cli-provider/src/cli_provider/command.rs=73
crates/code-cli-provider/src/cli_provider/config.rs=110
crates/code-cli-provider/src/cli_provider/limits.rs=44
crates/code-cli-provider/src/cli_provider/parser.rs=216
crates/code-cli-provider/src/cli_provider/runtime.rs=261
crates/code-cli-provider/src/cli_provider/tests.rs=102
```

### Changed Files
```
crates/code-cli-mcp/src/lib.rs
crates/code-cli-mcp/src/client.rs
crates/code-cli-mcp/src/config.rs
crates/code-cli-mcp/src/error.rs
crates/code-cli-mcp/src/io.rs
crates/code-cli-mcp/src/lifecycle.rs
crates/code-cli-mcp/src/pending.rs
crates/code-cli-mcp/src/tests.rs
crates/code-cli-mcp/src/types.rs
crates/code-cli-provider/src/cli_provider.rs
crates/code-cli-provider/src/cli_provider/command.rs
crates/code-cli-provider/src/cli_provider/config.rs
crates/code-cli-provider/src/cli_provider/limits.rs
crates/code-cli-provider/src/cli_provider/parser.rs
crates/code-cli-provider/src/cli_provider/runtime.rs
crates/code-cli-provider/src/cli_provider/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo check -p code-cli-mcp`
- [x] `cargo test -p code-cli-mcp`
- [x] `cargo check -p code-cli-provider`
- [x] `cargo test -p code-cli-provider cli_provider`
- [x] `cargo clippy -p code-cli-mcp --all-targets -- -D warnings`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] Targeted production risk pattern scan for new provider/MCP modules: no `unwrap()`, `expect()`, or `panic!`
- [x] Targeted function-length scan for new provider/MCP modules: no function over 40 lines
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] `cargo build --release`

### Session End
- [x] Full quality gates are green.
- [x] Release build succeeds.
- [x] Next session can continue from this split module structure.

---

## [2026-05-01] Session #18 - Auth Module Split

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix `crates/code-cli-core/src/auth.rs` file-length rule violation.
- Split API-key resolution, OAuth credential parsing/persistence, credential locking, and tests into focused submodules.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Split `auth.rs` into focused submodules:
  - `auth/api_key.rs`
  - `auth/lock.rs`
  - `auth/oauth.rs`
  - `auth/prompt.rs`
  - `auth/tests.rs`
- [x] Reduced `crates/code-cli-core/src/auth.rs` from 914 lines to 19 lines.
- [x] Kept every new `auth/*` module below the 500-line file threshold.
- [x] Split the Windows credential-lock helper so auth production functions no longer exceed the 40-line warning threshold.
- [x] Moved auth tests into `auth/tests.rs` and avoided simple grep risk patterns in that test module.
- [x] Preserved public `crate::auth::*` API through re-exports.

### File Lengths
```
crates/code-cli-core/src/auth.rs=19
crates/code-cli-core/src/auth/api_key.rs=96
crates/code-cli-core/src/auth/lock.rs=158
crates/code-cli-core/src/auth/oauth.rs=197
crates/code-cli-core/src/auth/prompt.rs=134
crates/code-cli-core/src/auth/tests.rs=263
```

### Changed Files
```
crates/code-cli-core/src/auth.rs
crates/code-cli-core/src/auth/api_key.rs
crates/code-cli-core/src/auth/lock.rs
crates/code-cli-core/src/auth/oauth.rs
crates/code-cli-core/src/auth/prompt.rs
crates/code-cli-core/src/auth/tests.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core auth::`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`
- [x] Auth module function-length scan: no production function over 40 lines.

### Result
- File length violation for `auth.rs` is fixed.
- Estimated quality score improves to ~92/100 because both `query.rs` and `auth.rs` now comply with the file-length rule.

### Remaining Risks
- Other large files outside `query.rs` and `auth.rs` still remain over the 500-line warning threshold.
- `run_turn_loop` is still over the 40-line function warning threshold and should be split in a later pass.

### Session End
- [x] Auth file-length violation resolved with full verification green.

---

## [2026-05-01] Session #17 - Query Module Split

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Fix `crates/code-cli-core/src/query.rs` file-length rule violation.
- Split query helpers into focused submodules without changing runtime behavior.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Split `query.rs` into focused submodules:
  - `query/auto_compact.rs`
  - `query/hook_context.rs`
  - `query/message.rs`
  - `query/request.rs`
  - `query/stream.rs`
  - `query/tool_flow.rs`
  - `query/tests.rs`
- [x] Reduced `crates/code-cli-core/src/query.rs` from 1238 lines to 224 lines.
- [x] Kept every new `query/*` module below the 500-line file threshold.
- [x] Moved query tests into `query/tests.rs` and removed simple grep risk patterns from that test module.
- [x] Preserved runtime behavior; this was a structural refactor only.

### File Lengths
```
crates/code-cli-core/src/query.rs=224
crates/code-cli-core/src/query/auto_compact.rs=86
crates/code-cli-core/src/query/hook_context.rs=85
crates/code-cli-core/src/query/message.rs=22
crates/code-cli-core/src/query/request.rs=44
crates/code-cli-core/src/query/stream.rs=244
crates/code-cli-core/src/query/tests.rs=337
crates/code-cli-core/src/query/tool_flow.rs=271
```

### Changed Files
```
crates/code-cli-core/src/query.rs
crates/code-cli-core/src/query/auto_compact.rs
crates/code-cli-core/src/query/hook_context.rs
crates/code-cli-core/src/query/message.rs
crates/code-cli-core/src/query/request.rs
crates/code-cli-core/src/query/stream.rs
crates/code-cli-core/src/query/tests.rs
crates/code-cli-core/src/query/tool_flow.rs
WORKLOG.md
```

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core query::`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`

### Result
- File length violation for `query.rs` is fixed.
- Estimated quality score stays around ~91/100; maintainability improved by module boundaries.

### Remaining Risks
- `run_turn_loop` is still ~153 lines, so the next quality pass should split the high-level turn orchestration into smaller methods/functions.
- Other large files outside `query.rs` still remain over the 500-line warning threshold.

### Session End
- [x] Query file-length violation resolved with full verification green.

---

## [2026-05-01] Session #16 - Anthropic OAuth Quota Polling

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Implement `5h:X% wk:Y% sn:Z% op:W%` rate-limit display in TUI status bar by polling Anthropic's OAuth-only `/api/oauth/usage` endpoint.
- Single credential parser per Principle 7 (factored into `code-cli-core::auth`).
- Per-bucket merge of polled (account-wide) and stream (per-minute) data with 15-min stale fallback.
- Width-budget priority renderer (`5h > wk > op > sn`).

### Completed
- [x] Step 0: extracted `OauthCredentials`, `LoadError`, `SaveError`, `load_oauth_credentials`, `save_oauth_credentials`, `credentials_path`, `CredentialsLock` (cfg-split file lock for atomic credential writeback) into `code-cli-core::auth`.
- [x] Step 1: new `code-cli-provider::oauth_usage` module with `HttpClient` trait + `ReqwestHttpClient` production impl + `FakeHttpClient` test fake; `refresh_if_expired` (60s safety margin, env client_id override), `fetch_usage` (`5h`/`wk`/`sn`/`op` bucket mapping), `run_polling` (backoff state machine: 5xx linear 30/60/300, 429 honors Retry-After, 401 terminates).
- [x] Step 2: wired polling task into code-cli-tui lifecycle; renamed `App::rate_limits` ??`App::stream_rate_limits`; added `oauth_poll_rx` (`watch::Receiver<PollSnapshot>`), `oauth_poll_cancel` (`CancellationToken`), `polled_rate_limits_at`. Spawn at Anthropic provider selection; cancel before `SessionEnd`.
- [x] Step 3: replaced hardcoded `take(3)` in `render/status.rs` with width-budget priority renderer + per-bucket merge (`merge_buckets`, `format_with_width_budget`, `format_bucket_no_reset`, `compose_quota_status`).
- [x] Step 4: provider switch re-spawns or tears down task; model switch preserves polled buckets (account-wide quotas survive model swap).
- [x] Step 5: deferred to follow-up plan `anthropic-oauth-quota-multiprocess.md` (cross-process cache + lease).

### Env Vars Exposed
- `CODE_CLI_OAUTH_USAGE_POLL_SECS` ??override default 60s polling interval (clamp `[30, 600]`).
- `CODE_CLI_OAUTH_USAGE_ENABLE` ??opt-in override when `ANTHROPIC_API_KEY` is set (multi-account gate, Scenario 6).
- `CLAUDE_CODE_OAUTH_CLIENT_ID` ??override default OAuth client_id for token refresh (mitigation for client_id rotation, Scenario 5).

### Changed Files
```
crates/code-cli-core/Cargo.toml
crates/code-cli-core/src/auth.rs
crates/code-cli-provider/Cargo.toml
crates/code-cli-provider/src/lib.rs
crates/code-cli-provider/src/oauth_usage/mod.rs            (new)
crates/code-cli-provider/src/oauth_usage/refresh.rs        (new)
crates/code-cli-provider/src/oauth_usage/poll.rs           (new)
crates/code-cli-tui/Cargo.toml
crates/code-cli-tui/src/app.rs
crates/code-cli-tui/src/lib.rs
crates/code-cli-tui/src/stream.rs
crates/code-cli-tui/src/event/picker.rs
crates/code-cli-tui/src/commands/model.rs
crates/code-cli-tui/src/commands/provider.rs
crates/code-cli-tui/src/render/status.rs
Cargo.toml                                            (workspace tokio-util dep)
WORKLOG.md
```

### Verification
- [x] `cargo build --workspace`
- [x] `cargo build --release --workspace` (release-mode cleanliness)
- [x] `cargo test --workspace` ??all crates pass (78 code-cli-core + 35 code-cli-provider + 103 code-cli-tui)
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo fmt --all --check`
- [x] Production risk pattern scan: zero new `unwrap`/`expect`/`panic`/`todo`/`unimplemented` in non-test code paths
- [x] Grep verification: zero residual `app.rate_limits|self.rate_limits|.rate_limits =` in non-test code

### Result
- TUI status bar now displays `5h:0%(4h45m) wk:18%(5d6h) sn:2%(5d6h) | session:0m | ctx:0%` style for OAuth-authenticated Anthropic users ??feature parity with oh-my-claudecode HUD's display.
- Single credential parser eliminates drift risk between API-key and OAuth code paths (Principle 7).
- Polled + stream data merged per-bucket so per-minute buckets stay visible alongside account-wide quotas (Principle 2).

### Remaining Risks
- Cross-app race with Claude Code itself: file lock prevents two haifer-code processes from corrupting `.credentials.json`, but does NOT prevent Claude Code from overwriting our refreshed token. Mitigated by read-credentials-inside-lock; residual risk acknowledged in Pre-mortem #1.
- Multi-account misalignment if user has both `ANTHROPIC_API_KEY` (account A) and OAuth creds (account B): polling auto-disables unless `CODE_CLI_OAUTH_USAGE_ENABLE=1` is set.
- Anthropic could rotate the OAuth `client_id`; mitigation is the env override + `rl:auth-deprecated` sentinel, but recovery requires user action (env var or app update).
- API-key-only users (no OAuth credentials file) see `rl:pending` indefinitely ??by design, but may be confusing without docs.
- Cross-process polling coordination is deferred to follow-up plan; multiple haifer-code instances each poll independently in v1, slightly increasing API call volume.

### Session End
- [x] Anthropic OAuth quota polling completed with full verification green.

---

## [2026-05-01] Session #15 - Provider Retry Extraction

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Extract provider request opening and retry handling out of `run_turn_loop`.
- Add focused coverage for rate-limit retry behavior.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Extracted provider stream opening into `open_provider_stream`.
- [x] Split provider request building, stream-open error handling, rate-limit waiting, and prompt-too-long recovery into focused helpers.
- [x] Added regression coverage for rate-limit retry reopening the provider stream.
- [x] Reduced `run_turn_loop` from ~208 lines to ~176 lines.
- [x] Reduced `build_effective_system_prompt` from ~50 lines to ~29 lines.
- [x] Kept new production helper functions under the 40-line target.

### Changed Files
```
crates/code-cli-core/src/query.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-core rate_limit_retry_reopens_provider_stream`
- [x] `cargo test -p code-cli-core prompt_too_long_retry_rebuilds_request_after_compaction`
- [x] `cargo fmt --all`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`

### Result
- Estimated quality score improved from ~89/100 to ~90/100.
- Provider retry policy is now isolated and directly testable.
- PromptTooLong retry still rebuilds requests from compacted messages.

### Remaining Risks
- `run_turn_loop` is still the largest orchestration function at ~176 lines.
- Large files remain over the 500-line warning threshold, especially `code-cli-mcp/src/lib.rs`, `query.rs`, and `cli_provider.rs`.
- Server/API behavior still has less focused integration coverage than core/provider/TUI paths.

### Session End
- [x] Provider retry extraction completed with full verification green.

---

## [2026-05-01] Session #14 - Stream Loop Extraction

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Extract provider stream consumption out of `run_turn_loop`.
- Add focused tests around stream collection behavior.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Extracted provider stream consumption into `collect_assistant_turn`.
- [x] Split stream event application into `apply_stream_event` and `apply_success_stream_event`.
- [x] Added focused tests for stream forwarding and cancellation behavior.
- [x] Reduced `run_turn_loop` from ~248 lines to ~208 lines.
- [x] Kept production stream helper functions under the 40-line target except the remaining high-level loop.

### Changed Files
```
crates/code-cli-core/src/query.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-core collect_assistant_turn`
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`

### Result
- Estimated quality score improved from ~88/100 to ~89/100.
- The core stream collection behavior is now isolated and directly tested.

### Remaining Risks
- `run_turn_loop` is still ~208 lines; the next high-value split is provider request/retry handling.
- Large files remain over the 500-line warning threshold, especially `code-cli-mcp/src/lib.rs`, `query.rs`, and `cli_provider.rs`.

### Session End
- [x] Stream loop extraction completed with full verification green.

---

## [2026-05-01] Session #13 - AI Maintainability Push

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Add maintainability guardrails that help future AI edits stay safe.
- Continue reducing `run_turn_loop` complexity.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Added local quality gate script: `scripts/quality-check.ps1`.
- [x] Added GitHub Actions CI workflow for format, check, clippy, tests, release build, and dependency audit.
- [x] Added `docs/AI_MAINTAINABILITY.md` as a short contract for future AI edits.
- [x] Split more `run_turn_loop` responsibilities into focused helpers: assistant message append, text-only completion, tool-only turn limits, pre/post tool hooks, result append, and error-stop policy.
- [x] Added regression test proving `PromptTooLong` retry rebuilds the request from compacted messages.

### Changed Files
```
.github/workflows/ci.yml
docs/AI_MAINTAINABILITY.md
scripts/quality-check.ps1
crates/code-cli-core/src/query.rs
WORKLOG.md
```

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\quality-check.ps1 -SkipRelease`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`

### Result
- Estimated quality score improved from ~82/100 to ~88/100.
- The project is more AI-maintainable because future edits now have a documented contract, a repeatable local gate, CI enforcement, and a regression test around a subtle retry/compaction invariant.

### Remaining Risks
- 100/100 is not honest yet: `query.rs`, `code-cli-mcp/src/lib.rs`, `cli_provider.rs`, and several TUI files remain over the 500-line warning threshold.
- `run_turn_loop` is down to ~248 lines but still above the 40-line target; stream consumption should be split next.
- Server WebSocket cancellation still needs implementation/tests.

### Session End
- [x] AI maintainability push completed with full verification green.

---

## [2026-05-01] Session #12 - Quality Remediation Pass

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked existing dirty worktree before editing.
- [x] Ran `cargo check --workspace` successfully.

### Scope
- Remove the highest-value production panic risks found in the quality assessment.
- Refactor the core turn loop where it can be done safely without changing behavior.
- Preserve unrelated existing worktree changes.

### Completed
- [x] Removed production `expect()` calls from `code-cli-mcp` task-handle management and JSON-RPC response handling.
- [x] Added explicit `McpError::Protocol` paths for poisoned task-handle mutexes.
- [x] Changed malformed JSON-RPC response handling from panic assumption to warning + ignore.
- [x] Extracted `run_turn_loop` helper functions for user-prompt hook context, turn progress, auto-compaction, token-budget compaction, request construction, and status event sending.
- [x] Fixed request rebuilding after compaction so token-budget and PromptTooLong recovery use the compacted message list on retry.

### Changed Files
```
crates/code-cli-mcp/src/lib.rs
crates/code-cli-core/src/query.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-mcp`
- [x] `cargo test -p code-cli-core`
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`
- [x] Production risk pattern scan: `unwrap/expect/panic/todo/unimplemented = 0`

### Remaining Risks
- `run_turn_loop` is improved but still long (~422 lines); further splitting should focus on stream consumption and tool execution in separate passes.
- The worktree still contains unrelated pre-existing changes outside this pass.

### Session End
- [x] Quality remediation pass completed with full verification green.

---

## [2026-05-01] Session #11 - Project Quality Assessment

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO and known issue references.
- [x] Observed existing dirty worktree before assessment.

### Scope
- Assess current project quality with build, test, lint, formatting, risk-pattern, and maintainability checks.
- Do not modify production code during the assessment.

### Completed
- [x] Ran `cargo check --workspace`.
- [x] Ran `cargo test --workspace`.
- [x] Ran `cargo fmt --all --check`.
- [x] Ran `cargo clippy --workspace --all-targets -- -D warnings`.
- [x] Audited large Rust files, long functions, TODOs, unsafe usage, production unwrap/expect/panic patterns, dependency duplication, docs/CI presence, and dirty worktree state.

### Assessment Result
- Overall score: 78/100.
- Strong points: clean compile/test/fmt/clippy, modular workspace split, broad TUI/core/tool tests, documented architecture.
- Main risks: 11 Rust files over 500 lines, several very long core functions, 4 production `expect()` uses in `code-cli-mcp`, no visible GitHub CI workflow, no `cargo audit` installed, server crate has no direct tests, current worktree is dirty.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] Recorded project quality score and major risks.
- [x] Confirmed release build succeeds.

---

## [2026-05-01] Session #10 ??Readable Workspace Counters

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Reviewed the compact workspace status renderer.

### Completed
- [x] Replaced unclear `F/C/R/!` compact counters with readable labels from side-panel i18n.
- [x] Added width-aware counter fallback: full labels when space allows, then fewer lower-priority fields on narrow panels.
- [x] Added focused unit tests for readable counter rendering and narrow-width fallback.

### Changed Files
```
crates/code-cli-tui/src/render/side_panel/status.rs
WORKLOG.md
```

### Verification
- [x] `cargo test -p code-cli-tui counter_tail`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The worktree already contains unrelated modified files outside this change scope; they were left intact.

---

## [2026-05-01] Session #9 ??Workspace Status Counter Explanation

### Session Start
- [x] Read `WORKLOG.md` and reviewed current TODOs.
- [x] Ran `cargo check --workspace` successfully.
- [x] Investigated the workspace status counters shown as `F0 C0 R0 !0`.

### Current TODO Context
- Dynamic light/dark theme color application remains open.
- Unit tests for `format_tool_start`, `format_turn_tool_summary`, and `format_live_tool_summary` remain open.

### Notes
- `F`, `C`, `R`, and `!` are compact TUI workspace-panel counters rendered from `crates/code-cli-tui/src/render/side_panel/status.rs`.

### Session End
- [x] Answer prepared for the workspace status counter meaning.
- [x] Confirmed `cargo build --release` succeeds.

---

## [2026-04-04] Session #1 ??Project Initialization & Phase 1 MVP

### Goals
- Analyze Claude Code source
- Design and initialize the Rust project
- Implement Phase 1 MVP (buildable state)

### Completed
- [x] Wrote Claude Code source analysis document (`src/docs/00-project-analysis-ko.md`)
- [x] Architecture design (`docs/ARCHITECTURE.md`)
- [x] Installed Rust (1.94.1)
- [x] Created Cargo workspace (6 crates)
- [x] `code-cli-provider`: LlmProvider trait + Anthropic SSE implementation
- [x] `code-cli-tools`: Tool trait + 6 tools (Bash, Read, Write, Edit, Grep, Glob)
- [x] `code-cli-core`: Turn loop (query.rs) + session engine (engine.rs) + config (config.rs)
- [x] `code-cli-tui`: ratatui-based interactive TUI
- [x] `code-cli-server`: axum REST API + WebSocket streaming
- [x] `code-cli-mcp`: placeholder
- [x] `src/main.rs`: CLI entrypoint (3 modes: TUI/print/serve)
- [x] Release build successful (7.4 MB)
- [x] Multi-provider design documented (CLAUDE.md)
- [x] Development skills created (haifercode-dev, code-conventions)
- [x] CLAUDE.md completed (architecture, conventions, Phase plan)
- [x] Project memory saved

### Changed Files
```
haifercode/
?쒋?? Cargo.toml
?쒋?? Cargo.lock
?쒋?? CLAUDE.md
?쒋?? WORKLOG.md
?쒋?? src/main.rs
?쒋?? docs/ARCHITECTURE.md
?쒋?? .claude/settings.json
?쒋?? .claude/skills/haifercode-dev.md
?쒋?? .claude/skills/code-conventions.md
?쒋?? crates/code-cli-provider/
??  ?쒋?? Cargo.toml
??  ?붴?? src/ (lib.rs, types.rs, traits.rs, anthropic.rs, streaming.rs)
?쒋?? crates/code-cli-tools/
??  ?쒋?? Cargo.toml
??  ?붴?? src/ (lib.rs, traits.rs, registry.rs, orchestration.rs,
??            bash.rs, file_read.rs, file_write.rs, file_edit.rs,
??            grep.rs, glob.rs)
?쒋?? crates/code-cli-core/
??  ?쒋?? Cargo.toml
??  ?붴?? src/ (lib.rs, query.rs, engine.rs, config.rs)
?쒋?? crates/code-cli-tui/
??  ?쒋?? Cargo.toml
??  ?붴?? src/ (lib.rs)
?쒋?? crates/code-cli-server/
??  ?쒋?? Cargo.toml
??  ?붴?? src/ (lib.rs)
?붴?? crates/code-cli-mcp/
    ?쒋?? Cargo.toml
    ?붴?? src/ (lib.rs, types.rs)
```

### Decisions
- **Language**: Rust chosen (user request, performance advantage over Go)
- **Architecture**: Claude Code's query.ts/QueryEngine.ts pattern converted to Rust Stream
- **Multi-provider**: Not tied to a specific LLM ??dynamic switching via ProviderRegistry
- **Entry flow**: First run = setup wizard, subsequent runs = direct entry with saved config
- **Phase order change**: Multi-provider promoted to Phase 2 (user request)
- **Role split**: User = client, AI = senior developer (planning/design/development/design)

### Next Tasks (Phase 2)
- [ ] Implement ProviderRegistry
- [ ] OpenAI provider
- [ ] Ollama provider
- [ ] First-run setup wizard (TUI)
- [ ] --provider, --model CLI flags
- [ ] Per-request provider switching in API server
- [ ] /model, /provider slash commands

### Known Issues
- 1 warning: `ChatRequest.model` in `code-cli-server` is unused (will be used in Phase 2)
- Engine.submit() message synchronization incomplete (TODO comment)
- TUI scrolling is basic (no auto-scroll)

---

## [2026-04-04] Session #2 ??LLM Authentication System

### Goals
- Clean up and solidify LLM authentication before Phase 2
- Support multiple API key sources
- Detect existing Claude CLI credentials

### Completed
- [x] Created `auth.rs` module ??API key resolution chain
- [x] Resolution chain: env var ??config file ??Claude CLI credentials ??interactive prompt
- [x] Claude CLI credential reading (`~/.claude/.credentials.json`)
  - Reads `primaryApiKey` (Console users)
  - Reads `claudeAiOauth.accessToken` (Claude.ai subscription users, e.g. Max)
  - Token expiration check for OAuth tokens
  - `CLAUDE_CONFIG_DIR` env var support
- [x] API key format validation (length, allowed characters)
- [x] First-run setup wizard (interactive TUI mode only)
- [x] Clear error messages for non-interactive modes (--print, serve)
- [x] Config restructured: `AnthropicConfig` ??`ProviderEntry` (multi-provider ready)
  - Added `api_key: Option<String>` (direct storage)
  - Added `base_url: Option<String>` (Ollama/proxy support)
  - Added `default_provider_entry()` accessor methods
- [x] `main.rs` refactored ??clean separation of auth, print mode, banner, tool registry
- [x] 7 unit tests for auth (validation, resolution chain, priority)
- [x] Clippy clean on `code-cli-core`, all tests pass, release build OK

### Changed Files
```
crates/code-cli-core/src/auth.rs      (NEW ??170 lines + 90 lines tests)
crates/code-cli-core/src/config.rs    (restructured for multi-provider)
crates/code-cli-core/src/engine.rs    (adapted to new config, clippy fixes)
crates/code-cli-core/src/lib.rs       (export auth module)
src/main.rs                      (new auth flow, first-run setup, refactored)
```

### Auth Resolution Chain (Final)
```
1. Environment variable ($ANTHROPIC_API_KEY)
2. Config file (~/.code-cli/config.toml ??api_key)
3. Claude CLI (~/.claude/.credentials.json ??primaryApiKey or OAuth token)
4. Interactive prompt (TUI mode only, saves to config on request)
```

### Next Tasks
- [x] Fix Engine.submit() message synchronization bug ??Session #3?먯꽌 ?섏젙
- [x] Remove remaining unwrap() calls ??Session #3?먯꽌 ?섏젙
- [ ] Implement Grep in-process (remove rg dependency)
- [ ] Begin Phase 2: ProviderRegistry, OpenAI provider

---

## [2026-04-04] Session #3 ??CLI Providers + Code Review Fixes

### Goals
- CLI ?꾧뎄 ?ㅽ룿 諛⑹떇?쇰줈 硫?고봽濡쒕컮?대뜑 LLM ?몄텧 援ы쁽
- TUI ?щ옒??而ㅻ㎤??硫붾돱 援ы쁽
- ?꾩껜 肄붾뱶 由щ럭 諛?踰꾧렇 ?섏젙

### Completed

#### CLI Provider (`crates/code-cli-provider/src/cli_provider.rs`)
- [x] `CliProvider` 援ы쁽 ??CLI ?꾧뎄瑜??먯떇 ?꾨줈?몄뒪濡??ㅽ룿?섎뒗 LlmProvider
- [x] Claude CLI (`claude --print --output-format=stream-json`) ?뚯뒪???듦낵
- [x] Codex CLI (`codex exec --json`) ?뚯뒪???듦낵
- [x] Gemini CLI, Cursor CLI 肄붾뱶 以鍮?(誘몄꽕移섎줈 誘명뀒?ㅽ듃)
- [x] Windows .cmd ?뚯씪 吏??(cmd /C + 諛붿씠?덈━ 寃쎈줈 ?먯깋)
- [x] stream-json / JSONL 異쒕젰 ?뚯떛 (Claude + Codex ?щ㎎)
- [x] kill_on_drop + child guard濡??꾨줈?몄뒪 ?섎챸 愿由?- [x] ?꾨줈諛붿씠?붾퀎 args 鍮뚮뜑 (Claude: -p, Codex: ?꾩튂?몄닔)
- [x] CLI 紐⑤뱶 ??湲곕낯 紐⑤뜽 鍮꾩썙??CLI ?먯껜 湲곕낯媛??ъ슜

#### TUI ?щ옒??而ㅻ㎤??- [x] `/` ?낅젰 ???앹뾽 硫붾돱 (7媛?而ㅻ㎤??
- [x] Enter=諛붾줈?ㅽ뻾 (?몄닔 ?녿뒗 而ㅻ㎤??, Tab=?낅젰李?梨꾩?
- [x] ??댄븨 ?꾪꽣留? ?붿궡???먯깋
- [x] 泥??묒냽 ?섏쁺 硫붿떆吏 媛쒖꽑 (?꾨줈諛붿씠?? 紐⑤뱶, cwd ?쒖떆)
- [x] ?곹깭諛?媛쒖꽑 (CLI/API 紐⑤뱶 + 紐⑤뜽 ?쒖떆)

#### 肄붾뱶 由щ럭 ?꾩껜 ?섏젙 (25/25)
- [x] CRITICAL-1: ?뚯씪 ?꾧뎄 寃쎈줈 ?먯깋 諛⑹뼱 (`validate_file_path`)
- [x] CRITICAL-2: ?꾧뎄 ?ㅽ뻾 ??沅뚰븳 寃??(`check_permissions`)
- [x] CRITICAL-3: Grep ?뚮옒洹??몄젥??諛⑹? (`--` 援щ텇??
- [x] HIGH-1: Engine ???湲곕줉 ?먯떎 ??Arc<Mutex> 怨듭쑀
- [x] HIGH-2: orchestration unwrap() ???먮윭 ?몃뱾留?- [x] HIGH-3: server unwrap() ???덉쟾???⑦꽩
- [x] HIGH-4: config panic!() ??fallback
- [x] HIGH-5: config ?뚯씪 沅뚰븳 0o600 (Unix)
- [x] HIGH-6: ?쒕쾭 CORS ?ㅻ뜑 異붽?
- [x] HIGH-7: config unwrap() ??get_or_insert_with
- [x] MEDIUM 1~10: 紐⑤몢 ?섏젙 (UTF-8 ?덉쟾 truncate, TokenUsage ?댁쨷吏묎퀎, Retry-After ?뚯떛, Glob spawn_blocking, 踰꾩쟾 留ㅽ겕濡???
- [x] LOW 1~5: 紐⑤몢 ?섏젙
- [x] Clippy 寃쎄퀬 0媛??ъ꽦

### Changed Files
```
crates/code-cli-provider/src/cli_provider.rs  (NEW ??CLI ?꾨줈諛붿씠??
crates/code-cli-provider/src/lib.rs           (export)
crates/code-cli-provider/src/anthropic.rs     (Retry-After ?뚯떛)
crates/code-cli-core/src/engine.rs            (Arc<Mutex> 硫붿떆吏 ?숆린??
crates/code-cli-core/src/query.rs             (rate limit 由ы듃?쇱씠, usage ?섏젙)
crates/code-cli-core/src/config.rs            (unwrap/panic ?쒓굅, ?뚯씪 沅뚰븳)
crates/code-cli-tools/src/traits.rs           (validate_file_path, UTF-8 safe)
crates/code-cli-tools/src/orchestration.rs    (沅뚰븳 寃?? unwrap ?쒓굅)
crates/code-cli-tools/src/file_read.rs        (寃쎈줈 寃利?
crates/code-cli-tools/src/file_write.rs       (寃쎈줈 寃利?
crates/code-cli-tools/src/file_edit.rs        (寃쎈줈 寃利?
crates/code-cli-tools/src/grep.rs             (?몄젥??諛⑹?)
crates/code-cli-tools/src/glob.rs             (spawn_blocking)
crates/code-cli-tools/src/bash.rs             (exit code)
crates/code-cli-server/src/lib.rs             (CORS, unwrap ?쒓굅)
crates/code-cli-tui/src/lib.rs                (?щ옒??而ㅻ㎤??硫붾돱, UI 媛쒖꽑)
src/main.rs                              (CLI provider ?듯빀, 踰꾩쟾 留ㅽ겕濡?
docs/USAGE.md                            (?ъ슜 媛?대뱶 ?낅뜲?댄듃)
```

### Next Tasks
- [x] Grep ?명봽濡쒖꽭??援ы쁽 ??Session #4?먯꽌 ?꾨즺
- [x] Phase 2: ProviderRegistry, OpenAI API 吏곸젒 ?곌껐 ??Session #4?먯꽌 ?꾨즺
- [x] Phase 3: TUI 留덊겕?ㅼ슫 ?뚮뜑留? 沅뚰븳 ?ㅼ씠?쇰줈洹???Session #4?먯꽌 ?꾨즺

---

## [2026-04-04] Session #4 ??Phase 2~4 ?洹쒕え 援ы쁽

### Goals
- Phase 2 Multi-Provider ?꾩꽦
- TUI ?꾨㈃ 由ы뙥?좊쭅 (?먮낯 Claude Code ?ㅽ???
- ?먮낯 ?뚯뒪 湲곕뒫 ?ы똿 (?꾧뎄 媛뺥솕, ?몄뀡, 沅뚰븳, MCP)

### Completed

#### ?명봽??- [x] `haifercode install` ?쒕툕而ㅻ㎤??(cargo install --path .)
- [x] TUI ?댁쨷 ?낅젰 踰꾧렇 ?섏젙 (Windows KeyEventKind::Press ?꾪꽣)
- [x] USAGE.md ?ㅼ튂 媛?대뱶 ?낅뜲?댄듃

#### Phase 2: Multi-Provider ??- [x] ProviderRegistry (register/get/list/default) + 2 unit tests
- [x] OpenAI provider (Chat Completions SSE + function calling 蹂??
- [x] main.rs ?듯빀: OpenAI, Gemini, Cursor, Ollama 紐⑤몢 ?곌껐

#### TUI ?꾨㈃ 由ы뙥?좊쭅
- [x] Claude Code ?ㅽ???UI (??븷蹂??꾩씠肄?而щ윭 ?뚮쭏 10??
- [x] ?낅젰 ?덉뒪?좊━ (Up/Down ?붿궡??
- [x] ?먮룞 ?ㅽ겕濡?(?ㅽ듃由щ컢 以??섎떒 ?좎?, ?섎룞 ?ㅽ겕濡????댁젣)
- [x] Ctrl+C ?명꽣?쏀듃 (?ㅽ듃由щ컢 ??痍⑥냼, AtomicBool 湲곕컲)
- [x] 留덊겕?ㅼ슫 ?뚮뜑留?(pulldown-cmark: ?ㅻ뵫, 肄붾뱶釉붾줉, 蹂쇰뱶/?댄깶由? 由ъ뒪??
- [x] ?щ옒??而ㅻ㎤??14媛?(/exit, /clear, /model, /provider, /providers, /help, /compact, /save, /sessions, /resume, /approve, /cost)

#### ?꾧뎄 媛뺥솕 (?먮낯 湲곕뒫 ?ы똿)
- [x] Grep: output_mode 3醫? -A/-B/-C context, -i, type filter(19醫?, head_limit/offset, multiline, mtime ?뺣젹
- [x] Bash: timeout ?뚮씪誘명꽣 (湲곕낯 120s, 理쒕? 600s), description
- [x] Read: offset/limit 以??⑥쐞 ?쎄린, 256KB/10MB ?ш린 ?쒗븳, 以꾨쾲??異쒕젰
- [x] Write: description 媛쒖꽑
- [x] Edit: 1MB ?뚯씪 ?ш린 ?쒗븳
- [x] Glob: 100媛?寃곌낵 ?쒗븳, ?뚯슂?쒓컙 ?쒖떆
- [x] WebFetch (?좉퇋): HTML ?쒓렇 ?쒓굅, SSRF 李⑤떒, 5MB 泥?겕 ?ㅽ듃由щ컢
- [x] WebSearch (?좉퇋): DuckDuckGo Lite 寃??
#### ?몄뀡 & 沅뚰븳
- [x] ?몄뀡 ???蹂듭썝 (~/.code-cli/sessions/{id}.json)
- [x] ?꾧뎄 ?ㅽ뻾 沅뚰븳 ?쒖뒪??(auto_approve + /approve 而ㅻ㎤??
- [x] /cost ?좏겙 ?ъ슜???쒖떆

#### MCP ?대씪?댁뼵??- [x] JSON-RPC 2.0 over stdio 援ы쁽
- [x] connect/initialize/call_tool/refresh_tools

#### 蹂댁븞 ?섏젙 (肄붾뱶 由щ럭 湲곕컲)
- [x] CRITICAL: validate_file_path 寃쎈줈 ?먯깋 諛붿씠?⑥뒪 ?섏젙
- [x] CRITICAL: WebFetch SSRF ?대? ?ㅽ듃?뚰겕 李⑤떒
- [x] HIGH: WebFetch OOM ??泥?겕 ?ㅽ듃由щ컢 ?꾪솚
- [x] HIGH: FileRead OOM ??10MB ?덈? ?곹븳
- [x] HIGH: Engine::submit ?덉씠??而⑤뵒?????⑥씪 lock ?ㅼ퐫??- [x] HIGH: OpenAI SSE ?댁쨷 flush ??[DONE] drain ?쒓굅

### Changed Files
```
src/main.rs                              (install ?쒕툕而ㅻ㎤?? OpenAI import, WebFetch/WebSearch ?깅줉)
docs/USAGE.md                            (?ㅼ튂 媛?대뱶 ?낅뜲?댄듃)
crates/code-cli-provider/src/registry.rs      (NEW ??ProviderRegistry)
crates/code-cli-provider/src/openai.rs        (NEW ??OpenAI provider)
crates/code-cli-provider/src/lib.rs           (export 異붽?)
crates/code-cli-core/src/query.rs             (TurnParams 援ъ“泥? cancel 吏??
crates/code-cli-core/src/engine.rs            (cancel, save_session, load_session)
crates/code-cli-core/src/session.rs           (NEW ???몄뀡 ???蹂듭썝)
crates/code-cli-core/src/lib.rs               (session 紐⑤뱢 export)
crates/code-cli-tools/src/grep.rs             (?꾨㈃ ?ъ옉??????ㅽ럺)
crates/code-cli-tools/src/bash.rs             (timeout, description)
crates/code-cli-tools/src/file_read.rs        (offset/limit, ?ш린 ?쒗븳)
crates/code-cli-tools/src/file_write.rs       (description 媛쒖꽑)
crates/code-cli-tools/src/file_edit.rs        (1MB ?ш린 ?쒗븳)
crates/code-cli-tools/src/glob.rs             (100媛??쒗븳, ??대컢)
crates/code-cli-tools/src/web_fetch.rs        (NEW ??HTTP ?섏씠吏 媛?몄삤湲?
crates/code-cli-tools/src/web_search.rs       (NEW ??DuckDuckGo 寃??
crates/code-cli-tools/src/traits.rs           (validate_file_path 蹂댁븞 ?섏젙, auto_approve)
crates/code-cli-tools/src/orchestration.rs    (沅뚰븳 寃뚯씠??
crates/code-cli-tools/src/lib.rs              (web_fetch, web_search 紐⑤뱢)
crates/code-cli-tui/src/lib.rs                (?꾨㈃ ?ъ옉????Claude Code ?ㅽ???
crates/code-cli-tui/src/markdown.rs           (NEW ??留덊겕?ㅼ슫 ?뚮뜑留?
crates/code-cli-mcp/src/lib.rs                (?꾨㈃ ?ъ옉????MCP ?대씪?댁뼵??
crates/code-cli-mcp/src/types.rs              (?꾨㈃ ?ъ옉????MCP ???
```

### Next Tasks
- [x] MCP ?꾧뎄瑜?ToolRegistry???곌껐 ??Session #4?먯꽌 ?꾨즺 (mcp_tool.rs)
- [x] AgentTool (?쒕툕?먯씠?꾪듃 ?ㅽ룿) ??Session #4?먯꽌 ?꾨즺 (agent_tool.rs)
- [x] Auto-compaction ??Session #5?먯꽌 ?꾨즺
- [x] Git ?듯빀 ??Session #5?먯꽌 ?꾨즺
- [x] Project memory ??Session #5?먯꽌 ?꾨즺

---

## [2026-04-04] Session #5 ??Phase 4 ?꾩꽦 + Phase 5 ?쒖옉

### Goals
- Phase 4 ?⑥? ?묒뾽 ?꾨즺 (auto-compaction)
- Phase 5 ?쒖옉 (git ?듯빀, project memory)

### Completed

#### Auto-compaction (`crates/code-cli-core/src/compaction.rs`)
- [x] `estimate_tokens()` ??硫붿떆吏 ?좏겙 ??異붿젙 (~4 chars/token)
- [x] `should_compact()` ??而⑦뀓?ㅽ듃 ?덈룄??80% 珥덇낵 ???몃━嫄?- [x] `compact_messages()` ??LLM???붿빟 ?붿껌, 理쒓렐 4??蹂댁〈
- [x] `build_summary_prompt()` ??6媛吏 蹂댁〈 ??ぉ (?섎룄, 寃곗젙, ?뚯씪, ?먮윭, ?곹깭, 肄붾뱶)
- [x] ??猷⑦봽 ?먮룞 ?몃━嫄?(query.rs)
- [x] `/compact` ?섎룞 ?몃━嫄?(TUI)
- [x] `Engine::compact()` 硫붿꽌??
#### Git ?듯빀 (`crates/code-cli-core/src/git.rs` + `engine.rs`)
- [x] `GitInfo` 援ъ“泥?(branch, default_branch, changed_files, recent_commits)
- [x] `detect_git_info()` async ?⑥닔 (?ν썑 TUI ?덈줈怨좎묠??
- [x] ?쒖뒪???꾨＼?꾪듃??git 而⑦뀓?ㅽ듃 ?먮룞 ?쎌엯 (?숆린, ?쒖옉 ??1??
  - ?꾩옱 釉뚮옖移? ?대┛/?뷀떚 ?곹깭, 理쒓렐 5 而ㅻ컠
- [x] `enrich_system_prompt()` 硫붿꽌??
#### Project Memory (`crates/code-cli-core/src/memory.rs`)
- [x] `ProjectMemory` ???뚯씪 湲곕컲 key-value ??μ냼
- [x] ?꾨줈?앺듃蹂?寃⑸━ (`~/.code-cli/memory/{hash}.json`)
- [x] `remember()`, `forget()`, `list()`, `get()`, `format_for_prompt()`
- [x] ?쒖뒪???꾨＼?꾪듃??硫붾え由??먮룞 ?ы븿
- [x] `/remember <key> <value>`, `/forget <key>`, `/memory` ?щ옒??而ㅻ㎤??- [x] `Engine::remember()`, `Engine::forget()` 硫붿꽌??
#### Clippy & 鍮뚮뱶
- [x] Clippy 寃쎄퀬 0媛?(collapsible_if 3嫄??섏젙)
- [x] Release build ?깃났 (9.9 MB)

### Changed Files
```
crates/code-cli-core/src/compaction.rs  (NEW ??????뺤텞 紐⑤뱢)
crates/code-cli-core/src/git.rs        (NEW ??git ?좏떥由ы떚)
crates/code-cli-core/src/memory.rs     (NEW ???꾨줈?앺듃 硫붾え由?
crates/code-cli-core/src/lib.rs        (compaction, git, memory 紐⑤뱢 異붽?)
crates/code-cli-core/src/engine.rs     (compact, memory, git context, enrich_system_prompt)
crates/code-cli-core/src/query.rs      (?먮룞 compaction ?몃━嫄?
crates/code-cli-tui/src/lib.rs         (/compact, /remember, /forget, /memory 而ㅻ㎤??
```

### Next Tasks
- [x] Phase 5: 硫?곗뿉?댁쟾??/ swarm ??Session #5?먯꽌 ?꾨즺
- [x] Phase 5: ?뚮윭洹몄씤(?? ?쒖뒪????Session #5?먯꽌 ?꾨즺
- [x] Phase 5: ?먭꺽 ?몄뀡 ??Session #5?먯꽌 ?꾨즺
- [x] Phase 5: Custom provider ??Session #5?먯꽌 占쏙옙占쎈즺

---

## [2026-04-04] Session #5 異붽? ??Phase 5 ?꾩꽦

### Phase 5 Completed

#### Custom Provider (`config.rs` + `main.rs` + `auth.rs`)
- [x] `KNOWN_PROVIDERS`??"custom" 異붽?
- [x] `ProviderConfig.custom` ?꾨뱶 + 紐⑤뱺 ?묎렐???낅뜲?댄듃
- [x] `create_api_provider()`??"custom" 遺꾧린 (OpenAI ?명솚 + base_url ?꾩닔)
- [x] `is_optional_key_provider()` ??API ???좏깮??(vLLM, LM Studio ??

#### Hooks/Plugin System (`crates/code-cli-core/src/hooks.rs`)
- [x] `HookEvent` 6醫?(PreToolUse, PostToolUse, SessionStart, SessionEnd, PreMessage, PostMessage)
- [x] `HookDefinition` ????而ㅻ㎤?? tool_filter, timeout, blocking ?듭뀡
- [x] `HookManager` ??`.code-cli/hooks.toml`?먯꽌 濡쒕뱶
- [x] 蹂???뺤옣 (${TOOL_NAME}, ${SESSION_ID}, ${CWD})
- [x] ??猷⑦봽 ?듯빀 (query.rs ??PreMessage/PostMessage/PreToolUse/PostToolUse 諛쒕룞)
- [x] Engine ?듯빀 (?쒖옉 ??濡쒕뱶, TurnParams濡??꾨떖)

#### Multi-Agent Swarm (`crates/code-cli-core/src/swarm.rs`)
- [x] `TaskList` ??怨듭쑀 ?쒖뒪????(claim/complete/fail)
- [x] `SwarmTask`, `TaskStatus`, `SwarmConfig`
- [x] `run_swarm()` ??理쒕? 3媛?蹂묐젹 ?쒕툕?먯씠?꾪듃
- [x] `run_agent_task()` ???먯씠?꾪듃蹂??낅┰ ??猷⑦봽
- [x] `/swarm task1; task2; task3` TUI ?щ옒??而ㅻ㎤??
#### Remote Sessions (`crates/code-cli-server/src/lib.rs`)
- [x] `GET /api/sessions` ???몄뀡 紐⑸줉
- [x] `POST /api/sessions` ?????몄뀡 ?앹꽦
- [x] `GET /api/sessions/:id` ???몄뀡 ?곻옙占쏙옙
- [x] `DELETE /api/sessions/:id` ???몄뀡 ??젣
- [x] `POST /api/sessions/save` ???꾩옱 ?몄뀡 ???- [x] `ServerState`??provider_name, model, cwd 異붽?

#### 鍮뚮뱶 & QA
- [x] Clippy 寃쎄퀬 0媛?- [x] Release build ?깃났 (10.4 MB)
- [x] ?꾩껜 ?뚯뒪???듦낵

### Changed Files
```
crates/code-cli-core/src/hooks.rs       (NEW ???대깽?????쒖뒪??
crates/code-cli-core/src/swarm.rs       (NEW ??硫?곗뿉?댁쟾???ㅼ썫)
crates/code-cli-core/src/lib.rs         (hooks, swarm 紐⑤뱢 異붽?)
crates/code-cli-core/src/engine.rs      (hooks ?듯빀)
crates/code-cli-core/src/query.rs       (hooks 諛쒕룞 + TurnParams.hooks)
crates/code-cli-core/src/agent_tool.rs  (hooks ?명솚)
crates/code-cli-core/src/config.rs      (custom provider 異붽?)
crates/code-cli-core/src/auth.rs        (custom ???좏깮??
crates/code-cli-server/src/lib.rs       (?몄뀡 API 5媛??붾뱶?ъ씤??
crates/code-cli-tui/src/lib.rs          (/swarm ?щ옒??而ㅻ㎤??
src/main.rs                        (custom provider 遺꾧린, server ?몄텧 ?섏젙)
```

### Summary
Phase 1~5 ?꾩껜 ?꾨즺. HaiferCode???댁젣:
- 6媛?LLM ?꾨줈諛붿씠??吏??(Anthropic, OpenAI, Gemini, Cursor, Ollama, Custom)
- 10媛??꾧뎄 (Bash, Read, Write, Edit, Grep, Glob, WebFetch, WebSearch, Agent, MCP)
- ????먮룞 ?뺤텞 (auto-compaction)
- Git 而⑦뀓?ㅽ듃 ?먮룞 ?쎌엯
- ?꾨줈?앺듃 硫붾え由?(?몄뀡 媛?湲곗뼲)
- ?대깽?????쒖뒪??- 硫?곗뿉?댁쟾???ㅼ썫 ?ㅼ??ㅽ듃?덉씠??- API ?쒕쾭 ?몄뀡 愿由?- ?몄뀡 ???蹂듭썝

---

## [2026-04-05] Session #7 ??TUI ?먮낯 ?쇱튂 + ?쒖뒪???꾨＼?꾪듃 + ?깅뒫 理쒖쟻??
### Completed (50媛? ??ぉ)

#### ?쒖뒪???꾨＼?꾪듃 & ?꾧뎄
- [x] ?쒖뒪???꾨＼?꾪듃 9媛??뱀뀡 (?먮낯 prompts.ts ?꾩껜 ?ы똿)
- [x] ?꾧뎄 ?ㅻ챸 6媛??곸꽭??(Bash, Read, Edit, Write, Grep, Glob)
- [x] Session-specific guidance (AgentTool, Explore, SkillTool)
- [x] CLAUDE.md ?꾨젅?대컢 ?먮낯怨??숈씪 ("OVERRIDE any default behavior")
- [x] Shell 媛먯? (Windows: Git Bash ?먮룞 媛먯?, cmd.exe ?대갚)

#### TUI 鍮꾩＜??(?먮낯 theme.ts ?쇱튂)
- [x] ?됱긽 ?뚮쭏: 釉뚮옖???ㅻ젋吏, ?좎? 諛곌꼍 55,55,55, ?깃났/?먮윭 ?됱긽
- [x] ?좎? 硫붿떆吏: `> ?덈뀞` (> ?묐몢??+ ?뚯깋 諛곌꼍)
- [x] ?댁떆?ㅽ꽩??硫붿떆吏: `???덈뀞?섏꽭??` (???묐몢??+ 蹂쇰뱶)
- [x] ?꾧뎄 ?몄텧: `??Read src/main.rs` (愿꾪샇 ?놁쓬, ?ㅻ젋吏 蹂쇰뱶)
- [x] ?꾧뎄 寃곌낵: `?? result` (?먮낯 臾몄옄 + 5移??묐몢??
- [x] ?꾧뎄 洹몃９?? collapsed 紐⑤뱶?먯꽌 ?뚯씪紐?+ 以묐났 ?쒓굅
- [x] ?낅젰: `> Type a message?? (> ?묐몢??+ ?곷떒 援щ텇??
- [x] ?곹깭諛? `session:0m 쨌 ctx:3% 쨌 $0.12`
- [x] ?ㅽ뵾?? `?™쑔?뜯쑜?? ?쒗솚 + ?쒕뜡 ?숈궗 10醫?- [x] diff ?됱긽: ?먮낯 theme.ts 媛?(??젣: 122,41,54, 異붽?: 34,92,43)
- [x] 留덊겕?ㅼ슫: ?뚯씠釉??뚮뜑留? ?ㅻ뵫 ?곗퐫?덉씠?? 釉붾줉?몄슜 ??- [x] ?뚮쭏 ?쒖뒪?? Theme 援ъ“泥?(DARK + LIGHT)

#### ?깅뒫 理쒖쟻??- [x] ?ㅽ듃由щ컢 寃쎈웾 ?뚮뜑??(肄붾뱶釉붾줉, ?몃씪?몄퐫?? 蹂쇰뱶 吏??
- [x] Incremental markdown ?뚯떛 (stable prefix 罹먯떆)
- [x] SSE ?뚯꽌 zero-alloc (buffer.drain, str::from_utf8)
- [x] ?대깽??猷⑦봽: ?곕????대깽???곗꽑 (8ms ?대쭅)
- [x] syntect 50以?珥덇낵 ?ㅽ궢 + plain-text fast path

#### ?낅젰 & ?명꽣?숈뀡
- [x] ?ㅽ듃由щ컢 以??꾩껜 ?몄쭛 (Backspace, Left/Right, Ctrl+A/E/W/U)
- [x] ?ㅽ듃由щ컢 以?Enter ?쒖텧 (硫붿떆吏 ?먯엵 ?????꾨즺 ???먮룞 ?쒖텧)
- [x] ESC/Ctrl+C 利됱떆 ?ㅽ듃由щ컢 以묐떒 + "Interrupted" 硫붿떆吏
- [x] 留덉슦???쒕옒洹??띿뒪???좏깮 + OSC 52 ?대┰蹂대뱶 蹂듭궗
- [x] Home/End/PageUp/PageDown ?ㅽ겕濡?
#### ??猷⑦봽 & ?먮윭 泥섎━
- [x] max_output_tokens ?먮낯 ?쇱튂 (opus-4-6: 64k, sonnet: 32k)
- [x] MaxTokens 蹂듦뎄: ?먮낯 ?꾨＼?꾪듃 ("Resume directly ??no recap...")
- [x] ?곗냽 ?먮윭 媛먯? (3?곗냽 ?먮뒗 5珥?
- [x] ??吏꾪뻾 ?쒖떆 (5?대쭏??[Turn N/50])
- [x] max_turns 50 + 珥덇낵 ??紐낇솗??硫붿떆吏

#### 湲고?
- [x] ?꾧뎄蹂?而ㅼ뒪? 寃곌낵 ?뚮뜑留?(Bash=output, Read=lines, Edit=applied)
- [x] 醫낅즺 硫붿떆吏: ?몄뀡 鍮꾩슜/?좏겙 ?붿빟
- [x] ?⑥쐞 ?뚯뒪??13媛?(tools_display + markdown)
- [x] Clippy 寃쎄퀬 0媛?
### Changed Files (14媛?
```
crates/code-cli-tui/src/{lib,render,tools_display,markdown,event,app}.rs
crates/code-cli-core/src/{engine,query}.rs
crates/code-cli-provider/src/anthropic.rs
crates/code-cli-tools/src/{bash,file_read,file_edit,file_write,grep,glob}.rs
```

### Next Session Tasks (?먮낯 ?鍮??⑥? 李⑥씠??

#### HIGH ?곗꽑?쒖쐞
- [ ] 臾댄븳 猷⑦봽 洹쇰낯 ?섏젙 (CLAUDE.md ?몄뀡 ?쒖옉 吏??+ ?꾧뎄 ?곗뇙 ?몄텧 ???먯뿰?ㅻ읇寃?醫낅즺)
- [ ] ?ㅽ뵾?덈? `쨌` (middle dot) ?묐몢?щ줈 蹂寃?(?먮낯: `쨌 Thinking??)
- [ ] ?꾧뎄 ?붿빟 ??以??쒖떆 ("Searched 1 pattern, read 1 file, ran 2 bash commands??)
- [ ] 而ㅼ꽌媛 硫붿떆吏 ?곸뿭???붿긽 ?⑤뒗 臾몄젣 ?섏젙
- [ ] ?댁떆?ㅽ꽩??`?? ?묐몢???덉젙?곸쑝濡??쒖떆
- [ ] active_tool ?곹깭諛??붿긽 ?뺣━

#### MEDIUM ?곗꽑?쒖쐞
- [ ] 沅뚰븳 ?ㅼ씠?쇰줈洹??먮낯 ?ㅽ???(肄붾뱶釉붾줉 + Yes/No ?듭뀡 + Esc/Tab/Ctrl+E ?뚰듃)
- [ ] ?쇱씠???뚮쭏 config ?곌껐 (/theme 紐낅졊??
- [ ] ?꾧뎄 ?ㅽ뻾 以?`??$ command` ?щ㎎ (Bash 寃곌낵??$ ?묐몢??

#### LOW ?곗꽑?쒖쐞
- [ ] macOS?먯꽌 `?? ?щ낵 ?곸슜 (SYM_BULLET ?곸닔 ?곌껐)
- [ ] ?꾧뎄 寃곌낵 ?섏쐞 ?ㅼ뿬?곌린 (paddingLeft=5, ?먮낯 ?⑦꽩)
- [ ] ?ㅽ듃由щ컢 以?"??Tip: Press Shift+Enter to send a multi-line message" ?뚰듃

---

## [2026-04-05] Session #8 ??Phase 6 HIGH ?곗꽑?쒖쐞 6媛?+ 肄붾뱶而⑤깽??由ы뙥?좊쭅

### Goals
- Phase 6 HIGH ?곗꽑?쒖쐞 6媛???ぉ ?먮낯 ?뚯뒪 李몄“?섎ŉ ?섏젙
- 肄붾뱶而⑤깽??(40以?洹쒖튃) 以??由ы뙥?좊쭅
- ??猷⑦봽 臾댄븳 猷⑦봽 洹쇰낯 ?섏젙

### Completed

#### Phase 6 HIGH 6媛???ぉ
- [x] 而ㅼ꽌 ?붿긽 ?섏젙 ???ㅽ듃由щ컢 以?而ㅼ꽌 ?④? (`if !app.is_streaming` 媛??
- [x] ?ㅽ뵾??`쨌` ?묐몢????`?™쑔?뜯쑜?? ??`쨌` (middle dot) + shimmer ?④낵 + ?쒕뜡 ?숈궗 10醫?- [x] SYM_BULLET ?곸닔 ?듭씪 ???섎뱶肄붾뵫??`\u{25CF}` 20怨???`SYM_BULLET` (macOS ???명솚)
- [x] active_tool ?곹깭諛??붿긽 ??`handle_turn_complete()`?먯꽌 紐낆떆???대━??- [x] ?꾧뎄 ?붿빟 ??以??쒖떆 ??`[tool-summary]Searched for 1 pattern, read 1 file` + ? ??`rgb(44,50,62)` 諛곌꼍
- [x] ??硫붿떆吏 猷⑦봽 ?섏젙 ??利됱떆 ?쒖텧 ??2?꾨젅??吏??(?뚮뜑留??ъ씠??蹂댁옣)

#### ??猷⑦봽 臾댄븳 猷⑦봽 洹쇰낯 ?섏젙 (`query.rs`)
- [x] ?좏겙 踰꾩쭞 ?ъ쟾 泥댄겕 ??API ?몄텧 ??而⑦뀓?ㅽ듃 90% 珥덇낵 ???먮룞 ?뺤텞
- [x] PromptTooLong ?먮윭 蹂듦뎄 ??API ?먮윭 ???먮룞 ?뺤텞 + 2???ъ떆??- [x] ?곗냽 ?꾧뎄 ??2?④퀎 ?쒗븳 ??10?? ?곹깭 蹂닿퀬 ?붿껌, 20?? 媛뺤젣 以묐떒 + ?붿빟

#### ?먮낯 鍮꾩＜???쇱튂 異붽?
- [x] Tip ?뚰듃 ??泥???붿뿉??`??Tip: Press Shift+Enter to send a multi-line message`
- [x] ?대┰蹂대뱶 蹂듭궗 硫붿떆吏 ?쒓굅 ??臾댁쓬 蹂듭궗 (?먮낯 ?⑦꽩)
- [x] ?댁떆?ㅽ꽩??`?? ?됱긽 ??`CLR_TOOL` ??`CLR_ASSISTANT` (?먮낯 ?쇱튂)

#### 肄붾뱶而⑤깽??由ы뙥?좊쭅 (40以?洹쒖튃)
- [x] event.rs: 40以?珥덇낵 13媛???6媛?(41-44以?寃쎄퀎)
- [x] render.rs: 40以?珥덇낵 10媛???3媛?(?뚯꽌/?덉씠?꾩썐)
- [x] tools_display.rs: 40以?珥덇낵 3媛???0媛?- [x] unwrap() ?쒓굅 (鍮꾪뀒?ㅽ듃 肄붾뱶 0嫄?
- [x] Clippy 寃쎄퀬 0媛?
#### 異붿텧??怨듯넻 ?ы띁 (30+媛?
**event.rs**: `cancel_streaming`, `handle_scroll_key`, `handle_input_editing`, `dispatch_key`, `maybe_submit_queued`, `handle_normal_special`, `send_perm_answer`, `handle_menu_enter`, `format_tool_result_text`, `format_turn_tool_summary`, `handle_text_delta`, `handle_tool_start`
**render.rs**: `build_streaming_lines`, `cache_user/assistant/welcome/system_msg`, `render_welcome_info_line`, `status_bar_left/center/right`, `render_history_search`, `input_border_color`, `render_input_content/cursor`, `centered_rect`, `build_perm_header/options`, `build_menu/picker_items`
**tools_display.rs**: `flush_md`, `render_hunk_header`, `render_diff_line`, `render_warning_line`, `render_tool_summary_line`, `handle_common_line`, `collect_and_render_tool_group`, `render_single/multi_tool_collapsed`
**app.rs**: `push_system_msg`, `finish_background`

### Changed Files
```
crates/code-cli-core/src/query.rs           (??猷⑦봽: ?좏겙 踰꾩쭞, PromptTooLong 蹂듦뎄, 2?④퀎 ?꾧뎄 ?쒗븳)
crates/code-cli-tui/src/event.rs            (???붿뒪?⑥튂 由ы뙥?좊쭅, ?꾧뎄 異붿쟻, ??吏?? ?대┰蹂대뱶 臾댁쓬)
crates/code-cli-tui/src/render.rs           (?ㅽ뵾?댟? 而ㅼ꽌 ?④?, SYM_BULLET, ?붿빟 諛곌꼍, Tip ?뚰듃, ?⑥닔 遺꾨━)
crates/code-cli-tui/src/tools_display.rs    (SYM_BULLET, 怨듭쑀 ?ы띁 異붿텧, ?붿빟 ?ㅽ???
crates/code-cli-tui/src/app.rs              (turn_tool_counts, queued_submit_frame, push_system_msg, finish_background)
crates/code-cli-tui/src/lib.rs              (SYM_BULLET dead_code ?쒓굅, ???꾨뱶 珥덇린??
```

#### 異붽? ?먮낯 ?쇱튂 ?묒뾽 (6媛?
- [x] Bash ?꾧뎄 `??$ command` ?щ㎎ ??`$` ?묐몢??+ `?????? 蹂寃?- [x] ?꾧뎄 寃곌낵 ?ㅼ뿬?곌린 5移???event.rs 寃곌낵 ?щ㎎ ?⑤뵫 議곗젙
- [x] ?ㅽ듃由щ컢 以??꾧뎄 ?붿빟 ??`??Searching for 1 pattern, reading 1 file?? ?ㅼ떆媛??쒖떆
- [x] 肄붾뱶 釉붾줉 以꾨쾲????`?? 醫뚯륫 ?뚮몢由?+ 以꾨쾲??(render.rs + markdown.rs)
- [x] 沅뚰븳 ?ㅼ씠?쇰줈洹??먮낯 ?ㅽ?????肄붾뱶釉붾줉 + command_substitution 寃쎄퀬 + Esc/Tab/Ctrl+E ?뚰듃
- [x] ?쇱씠???뚮쭏 `/theme` 紐낅졊?????ㅽ겕/?쇱씠???좉? + 罹먯떆 臾댄슚??
#### 異붽? ?섏젙
- [x] 釉붾줉 而ㅼ꽌 ?붿긽 ??`current_response.trim().is_empty()` 泥댄겕
- [x] ?묐떟 ?뚯슂?쒓컙 ?쒖떆 ??turn_start 異붿쟻 + ?꾨즺 ??elapsed ?쒖떆
- [x] 臾댄븳 猷⑦봽 媛쒖꽑 ???좏겙 踰꾩쭞 ?ъ쟾 泥댄겕 + PromptTooLong 蹂듦뎄 + 2?④퀎 ?꾧뎄 ???쒗븳

### Next Tasks
- [ ] ?쇱씠???뚮쭏 ?ㅼ젣 ?됱긽 ?곸슜 (CLR_* ??app.theme 湲곕컲 ?숈쟻 ?뚮뜑留?
- [ ] ?⑥쐞 ?뚯뒪??異붽? (format_tool_start, format_turn_tool_summary, format_live_tool_summary)

---

## [2026-04-05] Session #6 ??遺꾩꽍 諛??ㅼ쓬 諛⑺뼢 寃??
### ?몄뀡 ?쒖옉 ?곹깭
- **鍮뚮뱶**: `cargo check` ?대┛ (寃쎄퀬 0, ?먮윭 0)
- **?뚯뒪**: 56媛?.rs ?뚯씪 (crates/) + 1媛?(src/main.rs)
- **Phase**: 1~5 ?꾩껜 ?꾨즺

### ?꾩옱 ?꾪궎?띿쿂 ?붿빟
```
haifercode (binary, ~10MB)
?쒋?? code-cli-provider  ??6媛??꾨줈諛붿씠??(Anthropic, OpenAI, Gemini, Cursor, Ollama, Custom, CLI)
?쒋?? code-cli-tools     ??18媛??꾧뎄 (Bash, Read, Write, Edit, Grep, Glob, WebFetch, WebSearch,
??                             AskUser, Task횞4, LSP, PlanWorktree횞4, Agent, MCP)
?쒋?? code-cli-core      ????猷⑦봽, ?붿쭊, ?몄뀡, ?뺤텞, git, 硫붾え由? ?? ?ㅼ썫, cron, 沅뚰븳, 鍮꾩슜
?쒋?? code-cli-tui       ??ratatui TUI (app, render, event, commands, tools_display, markdown, i18n)
?쒋?? code-cli-server    ??axum REST + WebSocket
?붴?? code-cli-mcp       ??MCP ?대씪?댁뼵??(stdio JSON-RPC)
```

---

## [2026-05-05] Session #93 - Coding Agent Product Autoreview

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.
- [x] Checked baseline product documentation for current scoring context.

### Scope
- Review code-cli as a coding-agent product from a senior Rust/product engineering perspective.
- Score strengths and weaknesses candidly without making code changes unless a critical issue appears.

### Findings
- [x] Verified baseline: `cargo check --workspace` passes.
- [x] Verified full test suite: `cargo test --workspace` passes.
- [x] Verified release build: `cargo build --release` passes.
- [x] Product is now substantially stronger than the older `docs/CODING_AGENT_REVIEW.md` baseline: RAG Graph, verify outcomes, `/undo-turn`, `/checkpoints`, response metrics, permission/agent execution UX, and API/server hardening are present.
- [x] Main product risks remain mental-model complexity, missing deterministic end-to-end product evals, incomplete API streaming payload documentation, CLI-provider safety boundary clarity, and large dirty worktree/release hygiene.

### Score
- Overall coding-agent product score: 8.4/10.
- Strong advanced-user/local-first coding agent; not yet a fully polished mainstream product.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Autoreview completed with no production code changes.
- [x] Release build confirmed.

---

## [2026-05-05] Session #94 - Product Hardening Items 1-5

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Checked dirty worktree before editing; many unrelated in-flight changes already exist, so this session will avoid reverting or normalizing them.

### Scope
- Implement the first five product-hardening items requested by the user:
  1. deterministic coding-agent product evals,
  2. TUI golden snapshot coverage,
  3. mental model documentation,
  4. SSE/WebSocket streaming payload documentation,
  5. CLI-provider safety boundary visibility in the TUI.
- Additionally, prepare a proposed differentiated LLM response UI/UX mockup for user review before implementation.

### Completed
- [x] Added five deterministic coding-agent product evals in `code-cli-core` covering read-only analysis, single-file write, default-mode mutation block, failed-tool recovery, and plan-mode write rejection.
- [x] Added exact golden row snapshots for key TUI side-panel states: running tool, permission attention, and CLI safety boundary.
- [x] Added `docs/MENTAL_MODEL.md` and linked it from `docs/INDEX.md`.
- [x] Expanded `docs/API.md` with concrete SSE/WebSocket streaming payloads for text, thinking, tools, usage, rate limits, verify outcomes, done metrics, errors, permission responses, and client guidance.
- [x] Made CLI-provider safety boundary more explicit in the TUI context panel: external CLI owns internal tools; code-cli only preflights edits and native hooks/MCP do not wrap external CLI tools.
- [x] Rewrote side-panel i18n labels as valid UTF-8 Korean/English strings while preserving the existing key set and adding the CLI boundary detail key.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core product_eval -- --nocapture`
- [x] `cargo test -p code-cli-tui golden_ -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Notes
- The worktree already had many unrelated modified files before this session; this session did not attempt to revert or normalize them.
- The LLM response UI/UX differentiator is intentionally not implemented yet; the user asked to see the design sketch first.

### Session End
- [x] Product hardening items 1-5 completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #95 - Tool Execution UI/UX Polish

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Improve only tool execution/result UI for Bash, Read, Edit, and Write.
- Do not touch the existing LLM response metrics/streaming UI that is already good.
- Make tool blocks more product-like: grouped intent labels, concise file/action summaries, safer Write distinction, and clearer Bash pass/fail summaries.

### Completed
- [x] Changed tool start labels from dense `Tool(...)` strings to scannable action rows for `Read`, `Bash`, `Update/Create`, and `Write`.
- [x] Added collapsed tool-work grouping by intent phase: Reading code, Searching code, Editing files, Writing files, Verifying, Running commands, and Using tools.
- [x] Kept collapsed groups clickable via a single main tool-work row while adding indented phase/detail rows underneath.
- [x] Improved tool result summaries: Read now shows path/range clearly, Edit/Write lead with applied/saved state, and Bash uses clearer ok/failed/pass wording.
- [x] Left the existing LLM response metrics/streaming UI untouched.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui tools_display -- --nocapture`
- [x] `cargo test -p code-cli-tui tool_lifecycle -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Tool execution UI/UX polish completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #96 - Sub-agent Result Analysis UX Sketch

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.

### Scope
- Inspect how sub-agent progress/results are currently represented.
- Produce a UI/UX sketch for result and analysis output that includes sub-agent contributions.
- No code changes planned until user approves the sketch.

### Findings
- [x] Current `/plan` and `/debug` already collect sub-agent outputs and pass them into the synthesis prompt.
- [x] Current Activity panel shows sub-agent progress and recent failed/completed rows, but final answer analysis does not visually preserve agent attribution.
- [x] Current consensus result cards trim each sub-agent output to a few visible lines, which is good for noise control but weak for explaining why the final analysis chose one conclusion.

### Proposed UX Direction
- Add a dedicated result/analysis block that separates final answer, sub-agent evidence, agreement/disagreement, and chosen decision.
- Keep raw sub-agent output available through existing details/expand paths, but make the visible result explain which agents influenced the conclusion.
- Do not change the already-good LLM response metrics UI.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Sub-agent result/analysis UX sketch prepared for user review.
- [x] Release build confirmed.

---

## [2026-05-05] Session #97 - Sub-agent Result Analysis UX Implementation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Implement the approved sub-agent result/analysis UX.
- Preserve existing LLM response metrics UI.
- Make `/plan` and `/debug` final synthesis explicitly show final decision, sub-agent consensus, decision trace, risks, and verification plan.

### Completed
- [x] Added an `Analysis Result` card to completed sub-agent swarm output so results show status, completed/failed counts, summary, and next action.
- [x] Added `Sub-agent Results`/`Sub-agent Consensus` sections using the existing compact per-agent cards, preserving attribution without dumping noisy raw prompts.
- [x] Added a `Decision Trace` preview for `/plan` and `/debug` consensus collection so users know the final answer must explain agreement, disagreement, and chosen path.
- [x] Updated the `/plan` and `/debug` synthesis prompt contract: final visible answer must include `Analysis Result`, `Sub-agent Consensus`, and `Decision Trace` with confidence, adopted evidence, rejected alternatives, risk, and verification plan.
- [x] Preserved existing LLM response metrics UI and tool execution UI.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui consensus_ -- --nocapture`
- [x] `cargo test -p code-cli-tui actions::polling -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Sub-agent result/analysis UX implementation completed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #98 - Full Feature Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before audit.

### Scope
- Audit broad feature health across CLI, TUI commands, tools, server/API, MCP, hooks, skills, swarm/sub-agent, sessions, and documentation promises.
- Reproduce broken or suspicious features where possible with deterministic local checks.
- Fix immediately only when the defect is clear, bounded, and safe.

### Feature Surface Audited
- [x] CLI entrypoints: `--help`, `serve --help`, `--version`, `--print`, `--image`, provider override.
- [x] API server smoke: `/api/health`, `/api/tools`, `/api/sessions` on localhost.
- [x] TUI provider switching path, including picker/provider aliases.
- [x] Core/test-covered surfaces: tools, sessions, permissions, MCP, hooks, skills, RAG graph, swarm/sub-agent, verify/checks, server SSE/WebSocket.
- [x] Static scan for unfinished markers and clippy regressions.

### Findings And Fixes
- [x] Fixed `code-cli --print` without `-p/--prompt`: it used to validate too late, after provider/config startup, so it could hang or fail slowly. It now exits immediately with `Error: --print requires --prompt (-p)`.
- [x] Fixed `--image` outside print mode: it was advertised as print-only but could be accepted and then ignored by interactive mode. It now exits immediately with `Error: --image can only be used with --print`.
- [x] Fixed advertised Ollama provider path: CLI help/docs mention Ollama, but `--provider ollama` was not accepted. It now maps to the local OpenAI-compatible custom endpoint at `http://localhost:11434` with default model `qwen2.5-coder`.
- [x] Fixed TUI `/provider ollama` and added an Ollama row to the provider picker so the same alias works interactively.
- [x] Fixed clippy regressions in provider picker initialization and recent tool-display formatting.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --bin code-cli -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider_picker -- --nocapture`
- [x] CLI smoke: `target/debug/code-cli.exe --help`, `serve --help`, `--version`, invalid `--print`, invalid `--image`.
- [x] API smoke: `/api/health` returned ok, `/api/tools` returned 21 tools, `/api/sessions` responded.
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Remaining Risk
- Live provider calls still depend on the user's external credentials/CLI installs/Ollama daemon, so this audit verifies routing and local runtime behavior, not every remote model backend.
- The worktree had many pre-existing unrelated modifications before this session; this session did not revert them.

### Session End
- [x] Full feature audit completed with three concrete broken UX paths fixed.
- [x] Release build confirmed.

---

## [2026-05-05] Session #99 - Korean TUI Encoding Regression

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before debugging.

### Scope
- Fix Korean text rendering regression shown in the TUI screenshot.
- Determine whether labels are corrupted in source or lost during Windows terminal rendering.
- Add regression coverage so Korean labels cannot silently degrade to question marks.

### Root Cause
- [x] Confirmed this was a source-regression, not a Windows terminal/font issue: `crates/code-cli-tui/src/render/side_panel/i18n.rs` had Korean side-panel labels degraded to literal question marks.
- [x] The screenshot title `???? Ctrl+B` matched the corrupted four-syllable `workspace` label (U+C791 U+C5C5 U+ACF5 U+AC04) exactly, so the TUI was faithfully rendering bad source text.

### Completed
- [x] Restored side-panel Korean labels as valid UTF-8 / Rust Unicode-escape strings where needed.
- [x] Fixed the permission hint label, including removal of an accidental control character before the Korean text.
- [x] Added regression coverage that every Korean side-panel label must contain Hangul and must not contain `??`.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui render::side_panel::i18n -- --nocapture`
- [x] `cargo test -p code-cli-tui render::side_panel -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Korean TUI side-panel encoding regression fixed and guarded by tests.
- [x] Release build confirmed.

---

## [2026-05-05] Session #100 - Slash Command Feature Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before auditing commands.

### Scope
- Audit all TUI slash-command functionality after the Korean encoding fix.
- Verify routing, argument parsing, picker flows, command aliases, and mode/provider/session commands.
- Fix concrete broken command paths discovered during the audit and add regression coverage.

### Audit Coverage
- [x] Enumerated all 39 built-in slash commands and verified `SLASH_COMMANDS`, `is_known_command`, dispatch, command palette behavior, and command-description i18n paths.
- [x] Ran command-focused regression tests covering provider/model/approval/session/swarm/cron/hook/mcp/init/debug/undo/reindex/picker flows.
- [x] Scanned command/i18n surfaces for residual `??` mojibake in user-facing command copy.

### Findings And Fixes
- [x] Fixed permission picker English labels that still contained literal `??` separators; replaced with stable Unicode em-dash separators.
- [x] Added a command-copy regression test so built-in command descriptions and approval picker/help copy cannot silently degrade to `??` again.
- [x] Fixed `/providers` so the advertised Ollama alias appears in the provider list, not only in `/provider ollama` and the provider picker.
- [x] Fixed provider picker default selection for Ollama: because Ollama is implemented through the `custom` provider internally, the picker now maps a custom `http://localhost:11434` entry back to the `ollama:api` row.
- [x] Updated unknown-provider help text to include `ollama` in both English and Korean.

### Verification
- [x] `cargo test -p code-cli-tui commands -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider_picker -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Slash command feature audit completed.
- [x] Two command UX defects were fixed and guarded by tests.
- [x] Release build confirmed.

---

## [2026-05-05] Session #101 - Custom Provider Local LLM Presets

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Treat Ollama and other local OpenAI-compatible servers as `custom` provider presets, not first-class providers.
- Add local endpoint shortcuts for common local runtimes while keeping engine/provider internals unified under `custom`.
- Update TUI provider picker, `/provider` command, CLI provider override, help text, and regression tests.

### Completed
- [x] Added shared local provider preset metadata in `code-cli-core`: `ollama`, `lmstudio`, `llamacpp`, and `vllm` now all configure `provider.custom` instead of becoming first-class providers.
- [x] Updated CLI `--provider <preset>` so local presets map to `custom` with the preset base URL and default model.
- [x] Updated TUI `/provider <preset>` and provider picker: local runtimes appear under a `Local / Compatible` section and store as `custom` internally.
- [x] Updated `/providers` to show local presets separately as `custom:<preset>` instead of listing Ollama as a provider.
- [x] Preserved legacy `/provider ollama` and old picker values as shortcuts for compatibility.
- [x] Updated config/provider/usage docs to describe local runtimes as custom provider presets.

### Verification
- [x] `cargo test -p code-cli-core config::tests -- --nocapture`
- [x] `cargo test --bin code-cli -- --nocapture`
- [x] `cargo test -p code-cli-tui commands -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Local LLM provider model simplified: one `custom` provider path, multiple local presets.
- [x] Release build confirmed.

---

## [2026-05-05] Session #102 - Custom Endpoint Single Local LLM Path

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Reverse the local preset picker/shortcut structure from Session #101 because it made the provider UX more complex.
- Treat `Custom / Local Endpoint` as the only local LLM entry point.
- Preserve the expected setup flow: base URL input -> optional API key input -> model fetch/select.
- Keep legacy `[provider.ollama]` config migration only for existing users; do not advertise Ollama/LM Studio/llama.cpp/vLLM as provider rows or shortcuts.

### Completed
- [x] Removed shared local preset metadata and provider choice generation from `code-cli-core`.
- [x] Removed CLI `--provider ollama|lmstudio|llamacpp|vllm` handling; CLI provider override now accepts only real providers: `anthropic`, `openai`, `gemini`, `cursor`, `custom`.
- [x] Removed the provider picker's `Local / Compatible` section and the four preset rows.
- [x] Renamed the custom picker/list label to `Custom / Local Endpoint` so the single path is obvious without adding extra choices.
- [x] Ensured selecting `Custom / Local Endpoint` always enters base URL capture first, then optional key capture, then model discovery through the existing auth/model flow.
- [x] Updated `/providers`, unknown-provider help, CLI help, and docs to stop advertising local preset shortcuts.
- [x] Kept old `[provider.ollama]` config migration to `provider.custom` so previously written configs do not break.

### Verification
- [x] `cargo test --bin code-cli -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider -- --nocapture`
- [x] `cargo test -p code-cli-tui commands::provider_picker -- --nocapture`
- [x] `cargo test -p code-cli-core config::tests -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Reverted the over-complex local preset UX.
- [x] Custom Endpoint is now the single local/custom OpenAI-compatible setup path.
- [x] Release build confirmed.

---

## [2026-05-05] Session #103 - Slash Command Product Audit

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before auditing commands.

### Scope
- Audit the requested slash commands for actual implementation, overlap, and product necessity.
- Identify duplicate or overly developer-facing commands before removing anything.

### Audit Findings
- [x] `remember`, `forget`, and `memory` are one feature family. They are useful, but should be grouped as Memory in help/palette rather than treated as three unrelated commands.
- [x] `swarm`, `swarm-run`, and `retry-subagents` are one workflow. `swarm-run` is an implementation confirmation step and should be hidden from the normal command palette; `retry-subagents` is useful but only after failures.
- [x] `cron` is currently a weak/dead user-facing command: it only lists/removes tasks, while the advertised scheduling command `/loop` was removed. This should be removed from public commands or the scheduler creation flow must be restored.
- [x] `ralph` overlaps with long-running autonomous execution and can run indefinitely until the model prints `DONE`; high-risk UX. It should be hidden/experimental or removed from public commands.
- [x] `skill`, `hook`, `mcp`, `init`, and `reindex` are advanced developer/admin commands. Keep capabilities, but they should not clutter the default command palette for normal coding-agent users.
- [x] `undo`, `undo-turn`, `checkpoints`, and `changes` are one file-change/history feature. They are valuable, but duplicate mental model; better grouped under a single Changes/History UX.
- [x] `verify` is useful if `[verify].command` exists; otherwise it is noise. It should be visible conditionally.
- [x] `view` duplicates the common `@file` discovery surface partly, but it has a distinct local read-only overlay and is safe to keep.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tui commands -- --nocapture`
- [x] `cargo build --release`

### Session End
- [x] Completed product audit without deleting commands.
- [x] Recommended a two-tier command model: default user commands vs advanced/admin commands.
- [x] Release build confirmed.

### Follow-up Implementation
- [x] Kept `/ralph` visible per product decision.
- [x] Hid noisy/advanced commands from the default help and command palette while keeping them dispatchable for compatibility: `/remember`, `/forget`, `/swarm-run`, `/retry-subagents`, `/cron`, `/skill`, `/hook`, `/reindex`, `/undo-turn`, `/checkpoints`.
- [x] Consolidated memory management under `/memory` with subcommands:
  - `/memory`
  - `/memory list`
  - `/memory set <key> <value>`
  - `/memory forget <key>`
- [x] Removed stale `/loop` scheduling copy from `/cron` usage text because `/loop` is no longer implemented.
- [x] Added regression coverage proving hidden commands do not appear in the default palette but remain dispatchable.

### Follow-up Verification
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

---

## [2026-05-05] Session #104 - Ralph Product Feature

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Promote Ralph from a minimal loop command into a deliberate product feature.
- Product constraint: no existing users yet, so no backwards-compatibility burden.
- Keep `/ralph` visible and make it safer, clearer, and test-covered.

### Completed
- [x] Expanded `RalphLoopState` to retain task text, current iteration, and a safety iteration cap.
- [x] Implemented `/ralph [--max N] <task>` with default max 20 turns and hard max 100 turns.
- [x] Added `/ralph status` and `/ralph stop`.
- [x] Reworked the initial and continuation prompts so Ralph does concrete work across turns and only finishes on a standalone final `DONE`.
- [x] Made DONE detection safer: the sentinel must be a standalone line outside fenced code blocks.
- [x] Added max-iteration stop behavior to avoid runaway cost/tool loops.
- [x] Allowed `/ralph stop` and `/ralph status` while a response is streaming; other streaming slash commands remain blocked.
- [x] Updated English/Korean command copy for Ralph.
- [x] Added focused regression tests for parsing, prompts, DONE detection, and streaming command allowance.

### Verification
- [x] `cargo test -p code-cli-tui commands::ralph -- --nocapture`
- [x] `cargo test -p code-cli-tui event::keys::streaming -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Ralph is now a first-class visible autonomous-loop command.
- [x] Release build confirmed.

---

## [2026-05-05] Session #105 - Graph Visibility UX

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Make the existing code graph visible as a product differentiator.
- Start with minimal-risk UX: surface GraphQuery activity/results in TUI state and side panel without rewriting the graph engine.


### Completed
- [x] Added GraphQuery-specific workspace state so the TUI keeps the latest semantic graph lookups instead of burying them inside raw tool JSON.
- [x] Parsed both GraphQuery output shapes: flat `{ nodes, edges }` results and traversal rows with `node` + `edges_out`.
- [x] Added compact graph result summaries to the streaming transcript: `graph: N nodes, M files, E edges`.
- [x] Added a `Graph Context` card to the side-panel Context tab showing latest query, counts, preview symbols, and session lookup count.
- [x] Kept the implementation low-risk by not changing the graph index, GraphQuery tool API, or LLM provider flow.
- [x] Split graph parsing/rendering into dedicated modules so `workspace/state.rs` remains under the 500-line project threshold.
- [x] Added regression tests for GraphQuery JSON parsing, workspace state rollup, transcript formatting, and side-panel count display.

### Verification
- [x] `cargo test -p code-cli-tui graph -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Graph differentiation is now visible in the TUI without rewriting graph internals.
- [x] Release build confirmed.

---

## [2026-05-05] Session #106 - Gemini Tool Result UX Fix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Investigate screenshot where Gemini CLI runs show generic `tool_result` rows instead of useful tool names/results.
- Fix the CLI event parser/TUI mapping so Gemini delegated tool activity is understandable.

### Completed
- [x] Confirmed the screenshot is a Gemini CLI delegated-tool parsing issue, not a Gemini model quality issue.
- [x] Fixed bare Gemini `tool_result` events so they match the pending `function_call` by ordered pending-tool state instead of falling back to generic `tool_result`.
- [x] Added stdout/stderr/exit-code based inference so unmatched Gemini shell results display as `Bash`, not `tool_result`.
- [x] Removed noisy orphan `tool_result completed` rows when Gemini emits an uninformative completion marker with no pending tool and no output.
- [x] Cleaned successful stdout summaries so the UI shows the useful output line instead of `success stdout: ...` boilerplate.
- [x] Added regression tests for the exact bare Gemini `tool_result` shape shown in the screenshot.

### Verification
- [x] `cargo test -p code-cli-provider gemini_parser -- --nocapture`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Gemini CLI tool output should now render as meaningful `Bash` activity/results instead of generic `tool_result` rows.
- [x] Release build confirmed.

---

## [2026-05-05] Session #107 - Graph Engine Analysis

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.

### Scope
- Analyze the current graph engine implementation end-to-end.
- Cover indexing, storage, query behavior, prompt injection, GraphQuery tool, strengths, weaknesses, and next product/engineering steps.

### Completed
- [x] Analyzed `code-cli-index` architecture: `Graph`, `GraphHandle`, crawler, parser dispatch, storage shards, prompt formatter, and view file.
- [x] Analyzed `GraphQueryTool` behavior, output shapes, permission model, and generation-safety path.
- [x] Analyzed runtime integration: background build at engine init, prompt-time `[Graph Context]` injection, `/reindex`, and TUI Graph Context surfacing.
- [x] Identified strengths, correctness risks, product gaps, and recommended next engineering sequence.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Graph engine analysis completed; no production code changes were required.
- [x] Release build confirmed.

---

## [2026-05-05] Session #108 - Graph Engine Correctness Fixes

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Fix the graph correctness issues found in Session #107.
- Priorities: preserve parsed edges into query traversal, make kind filters exact, and align graph injection documentation/env naming.

### Completed
- [x] Fixed parsed code edge persistence: `GraphHandle` now collects parser `edges_outbound` from fresh and cached shards, then attaches them into the in-memory `Graph`.
- [x] Added `Graph::insert_code_edges` so symbol-level edges attach by node id and file-level import edges attach to all symbols in the source file.
- [x] Improved traversal target resolution: one-hop BFS now resolves direct node ids and short symbol names through `name_index`, so edges like `target: "AuthService"` resolve to local trait nodes.
- [x] Fixed `Graph::find` kind filtering from broad Code-vs-Doc discriminant matching to exact `CodeKind` / `DocKind` matching.
- [x] Removed misleading GraphQuery call-graph example; the tool now advertises import / implements-trait traversal, matching current engine capabilities.
- [x] Standardized graph injection documentation on `CODE_CLI_GRAPH_INJECTION`, while retaining `CODE_CLI_GRAPH_INJECTION` as a fallback env var for compatibility.
- [x] Updated `docs/RAG_GRAPH.md` to reflect shipped multi-language regex extractors and the remaining parser-depth limitation.
- [x] Added regression coverage for exact kind filters, file-level edge attachment, short target resolution, and GraphHandle parser-edge preservation.

### Verification
- [x] `cargo test -p code-cli-index -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Session End
- [x] Graph traversal now uses parsed edges instead of silently dropping them.
- [x] GraphQuery kind filters are now exact enough for product use.
- [x] Release build confirmed.

---
