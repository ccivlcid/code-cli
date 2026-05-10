# code-cli Work Log History

This file preserves the full pre-cleanup `WORKLOG.md` history. Keep current operating context in the root `WORKLOG.md`; append older completed sessions here when the root worklog grows too large.

Archived on: 2026-05-08

---
# code-cli Work Log

---

## [2026-05-08] Session #186 - Interview Prompt Popup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a TUI popup for `/interview` questions so interview mode is visually distinct from normal chat.
- Keep the existing interview turn model intact: assistant asks normal text, user answers in the normal input box.
- Avoid unrelated dirty workspace changes.

### Completed
- [x] Confirmed active interview prompt state and question extraction are present in the TUI runtime.
- [x] Render interview questions in a focused popup while keeping normal input submission.
- [x] Added regression coverage for interview popup rendering.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tui extract_interview_prompt -- --nocapture`
- [x] `cargo test -p code-cli-tui terminal_snapshot_shows_interview_prompt_overlay -- --nocapture`
- [x] `cargo test -p code-cli-tui interview -- --nocapture`
- [x] `cargo build --release`

### Session End
- [x] Interview prompt popup completed.
- [x] Release build confirmed.

---

## [2026-05-08] Session #185 - Product Introduction Slide Deck

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before deck creation.

### Scope
- Analyze the current code-cli repository and product documentation.
- Create an HTML product-introduction slide deck explaining what code-cli is and what it pursues.
- Include `/pen-edit`, code-cli's own context system, and slash-command product surface.
- Keep unrelated dirty workspace changes untouched.

### Completed
- [x] Extracted product positioning and evidence from README/docs.
- [x] Built a 10-slide HTML deck at `.tmp/code-cli-product-html/index.html`.
- [x] Generated visual assets for graph-first lookup, entrypoints, pen-edit, context system, slash commands, trust loop, provider modes, evals, and north-star positioning.
- [x] Added direct slide hash navigation support, for example `#slide-4`.

### Verification
- [x] `cargo check --workspace`
- [x] Regenerated HTML slide assets with `generate-assets.mjs`.
- [x] Rendered key slides through Playwright on a temporary localhost server.
- [x] `cargo build --release`

### Session End
- [x] Product introduction HTML slide deck completed.
- [x] Release build confirmed.

---

## [2026-05-08] Session #184 - TUI UI/UX Assessment

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before assessment.

### Scope
- Review TUI UI/UX quality from code, regression tests, and recent work log context.
- Score current TUI readiness and identify concrete remaining UX risks.
- Avoid unrelated dirty workspace changes.

### Findings
- [x] TUI render/overlay/permission/input regression suites pass.
- [x] Overall TUI UI/UX score: 7.6/10.
- [x] Strengths: strong ratatui regression coverage, CJK width handling, permission overlay clarity, command/input/paste safeguards, context/status visibility.
- [x] Main UX risks: side panel silently disappears on mid-width terminals, several Plan Pipeline setup labels remain hardcoded English, turn notice detail is populated but not rendered, tiny terminal overlays can disappear without fallback.

### Completed
- [x] Render the collapsed workspace rail whenever the full side panel cannot fit, including mid-width terminals where the panel is enabled but hidden by layout constraints.
- [x] Localized Plan Pipeline setup labels, hints, and role picker titles through `i18n`.
- [x] Show turn-notice detail in the status bar on wide terminals while keeping narrow status bars compact.
- [x] Added one-line fallback hints for auth and permission prompts when the terminal is too small for the full overlay.
- [x] Added Plan Pipeline setup-label localization regression coverage.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui plan_pipeline_setup_labels_are_localized -- --nocapture`
- [x] `cargo test -p code-cli-tui render -- --nocapture`
- [x] `cargo test -p code-cli-tui overlay -- --nocapture`
- [x] `cargo test -p code-cli-tui permission -- --nocapture`
- [x] `cargo test -p code-cli-tui input -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo build --release`

### Session End
- [x] TUI UI/UX assessment and priority fixes completed.
- [x] Release build confirmed.

---

## [2026-05-08] Session #183 - Plan Pipeline Context Setup Check

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.

### Scope
- Check Plan Pipeline setup and two-stage context handling.
- Verify whether internal Plan Pipeline prompts leak into persistent conversation history.
- Identify context-related risks without modifying unrelated dirty workspace changes.

### Findings
- [x] Plan Pipeline setup is entered from `Shift+Tab` when permission mode cycles to `Plan`.
- [x] Normal user submissions route into Plan Pipeline only while `PermissionMode::Plan` is active.
- [x] Plan stage sends the full internal plan prompt to the selected plan provider, but persists only a concise plan-stage history marker and the original user request.
- [x] Development stage sends the plan-stage output to the selected development provider for the current turn, but persists only a concise development-stage history marker and the original user request.
- [x] Engine-level `submit_with_content_and_history` replaces the submitted user message after the turn, so later context is kept slim without starving the current provider call.
- [x] Confirmed the Gemini-plan to Claude-development handoff is explicit: `build_development_prompt()` embeds `Plan-stage output` into the current development turn.
- [x] Confirmed wrap CLI providers no longer apply the old 8-message / 6k-character context truncation before Claude/Gemini/Codex receive code-cli-managed context.
- [x] Added a focused regression test proving development prompts include the plan output while development history omits it.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core submit_with_history_keeps_internal_prompt_out_of_persistent_history -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline_history_prompts_omit_internal_instructions -- --nocapture`
- [x] `cargo test -p code-cli-tui development_prompt_embeds_plan_output_without_persisting_it -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo test -p code-cli-provider cli_prompt -- --nocapture`
- [x] `cargo build --release`

### Session End
- [x] Plan Pipeline context setup checked.
- [x] Release build confirmed.

---

## [2026-05-08] Session #181 - Context Queue Investigation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace`; initial attempts timed out, final run passed after Cargo artifacts warmed.

### Scope
- Investigate why queued replies can appear to lose context after the model asks for a choice.
- Trace TUI queued-message handling, AskUserQuestion behavior, engine message history, and compaction/session context flow.

### Findings
- [x] Confirmed streaming Enter stores only one deferred `App::queued_message`; it is submitted after `TurnComplete` via `PendingAction::AliasSubmit`.
- [x] Confirmed `AskUserTool` only returns a `[ASK_USER]...` tool result marker; no TUI code currently pauses the native turn and captures the next user input as that tool's direct answer.
- [x] Confirmed choice carry-over is heuristic: `decision.rs` extracts option-looking lines from the final assistant text, then rewrites short replies like `B ...` on the next turn.
- [x] Confirmed actual model context is stored in `Engine.messages`; TUI display messages are separate and are not the source of provider context.
- [x] Confirmed automatic compaction can summarize older turns at 80%/90% of effective input budget and keeps the last four message pairs intact.

### Verification
- [x] `git -c safe.directory=C:/workspace/haifercode/code-cli-cli status --short`
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-core context_budget -- --nocapture`
- [x] `cargo test -p code-cli-core try_context_usage -- --nocapture`
- [x] `cargo test -p code-cli-core compaction -- --nocapture`
- [x] `cargo test -p code-cli-tui decision -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release` (first attempt failed because running `code-cli.exe` locked the output binary; stopped PID 36876 and reran successfully)

### Completed
- [x] Added code-cli-managed active input budget defaults: fast 32k, normal 64k, large 128k, max provider-limited.
- [x] Added managed output caps: fast 8k, normal 16k, large 32k, with explicit env override support.
- [x] Made automatic compaction thresholds use active input budget instead of raw provider context window.
- [x] Made provider requests use managed output caps instead of very large provider max-output defaults.
- [x] Made status-bar context percentage report pressure against code-cli's active context budget.
- [x] Strengthened decision-answer carry-over by writing matched choices as pinned context updates in the next model turn.

---

## [2026-05-08] Session #180 - Interview Flow Triage and Speed Fix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace`; current workspace fails before this change in `code-cli-pen-server` RustEmbed static asset configuration.

### Scope
- Investigate `/interview` `AskUserQuestion` failure and slow brownfield startup.
- Clarify `.code-cli/specs` reuse behavior.
- Improve `/interview` prompt/UI behavior without touching unrelated production code.

---

## [2026-05-07] Session #157 - Managed CLI Permission Popup UX

### Session Start
- [x] Reviewed the user-provided screenshot of the WRAP mode permission popup.
- [x] Identified duplicated choices and clipped long text in the TUI overlay.

### Scope
- Keep explicit selectable choices for WRAP mode permission.
- Remove duplicate numbered choices from the permission body.
- Wrap long permission summary text instead of truncating it with ellipses.

### Completed
- [x] Removed duplicated `1/2/3` option text from managed CLI permission summaries.
- [x] Added WRAP-specific TUI question and selectable labels: allow this turn, always allow this session, do not start.
- [x] Added plain-text wrapping for non-diff permission summaries.
- [x] Added TUI regression tests for WRAP permission options and wrapping.
- [x] Confirmed managed CLI approval still sends `permission_mode=bypass` and a runtime context override to the provider request.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui permission -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The popup keeps selectable choices; the fix removes only the duplicate copy from the body.
- Existing dirty worktree remains unrelated and was not reverted.

---

## [2026-05-07] Session #158 - Cursor CLI Windows Launcher Fix

### Session Start
- [x] Reviewed the screenshot error from provider selection.
- [x] Confirmed `agent` resolves to `C:\Users\HNW\AppData\Local\cursor-agent\agent.cmd`.
- [x] Inspected `agent.cmd` and `cursor-agent.ps1` launcher behavior.

### Scope
- Fix Cursor CLI WRAP mode on Windows without changing other CLI providers.
- Preserve the existing `.cmd/.bat` safety guard for non-Cursor shims.

### Completed
- [x] Added a Cursor-only Windows launcher path that bypasses `agent.cmd` and runs bundled `node.exe index.js` directly.
- [x] Kept Claude/Codex/Gemini/fallback CLI spawn behavior unchanged.
- [x] Added tests for Cursor version resolution and non-Cursor shim behavior.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-provider cursor -- --nocapture`
- [x] `cargo test -p code-cli-provider cli::command -- --nocapture`
- [x] `cargo test -p code-cli-provider -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The original failure came from passing a normal prompt argument through `cmd.exe` via `agent.cmd`; direct `node.exe` launch avoids `cmd.exe` re-parsing.
- This is intentionally scoped to `binary == "agent"` on Windows.

---

## [2026-05-07] Session #156 - Provider Smoke Tests

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Continued the multi-provider score improvement plan after Session #155 capability surface.

### Scope
- Add API/CLI provider smoke coverage that runs without API keys or real external CLIs.
- Cover OpenAI-compatible streaming behavior for custom/private endpoints.
- Cover CLI stream-json line recovery and malformed output behavior.

### Completed
- [x] Add OpenAI-compatible SSE parser smoke tests.
- [x] Add CLI stream line recovery smoke tests.
- [x] Run targeted provider tests.
- [x] Confirm workspace build health.

### Verification
- [x] `cargo fmt --all`
- [x] targeted provider tests
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Existing dirty worktree remains unrelated and will not be reverted.

---

## [2026-05-07] Session #155 - Provider Capability Surface

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Start the multi-provider score improvement plan in order.
- Add a first-class provider capability model.
- Surface Native/Custom/Wrap runtime badges in provider UX.
- Strengthen managed CLI wrap-mode permission wording.

### Completed
- [x] Add `ProviderCapabilities` to the provider abstraction.
- [x] Wire API/custom/CLI providers to report capability.
- [x] Show capability badges in provider picker/status messages.
- [x] Update wrap-mode permission copy and tests.
- [x] Update provider documentation.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-provider capability -- --nocapture`
- [x] `cargo test -p code-cli-core provider_factory -- --nocapture`
- [x] `cargo test -p code-cli-tui provider -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli -- --nocapture`
- [x] `cargo build --release`

### Notes
- Existing dirty worktree remains unrelated and will not be reverted.
- Implemented the first multi-provider score-improvement slice: explicit `NATIVE` / `CUSTOM` / `WRAP` capability surface and clearer wrap-mode safety warning.
- `git status` still shows unrelated existing dirty files such as `crates/code-cli-tools/src/pen.rs`, `crates/code-cli-tui/src/commands/pen_edit.rs`, `src/main.rs`, `.tmp/`, `npm/`, and planning docs.

---

## [2026-05-07] Session #154 - Product Competitiveness Assessment

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before assessment.

### Scope
- Assess code-cli's coding-agent product competitiveness against current agent tools.
- Score strengths, gaps, and release/product readiness from the current repository state.

### Completed
- [x] Review current product docs, roadmap, benchmark specs, and graph architecture.
- [x] Compare against current official competitor capabilities.
- [x] Summarize score, risks, and next priorities for the user.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Existing worktree is already dirty with many modified and untracked files; this session will not revert unrelated changes.
- Git status required `-c safe.directory=C:/workspace/haifercode/code-cli-cli` because repository ownership differs from the current Windows user.
- Product score: strong technical differentiator, but not yet release-grade competitive proof because benchmark runners and deterministic agent evals are still missing.

---

## [2026-05-07] Session #153 - Full TUI Render Sweep

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Investigated request to verify whether the full screen still has broken rendering.

### Scope
- Re-check the broad TUI render surface after the Tool Output overlay opacity and large mention I/O fixes.
- Confirm workspace build health without making unrelated UI changes.

### Completed
- [x] Ran the broad `code-cli-tui` render regression suite covering main layout, side panel, messages, markdown, wrapping, status, input, streaming state, and related render behavior.
- [x] Ran the `code-cli-tui` overlay regression suite covering modal/overlay rendering paths.
- [x] Confirmed the prior Tool Output modal fix is covered by the passing overlay/tool-output tests.
- [x] Confirmed large file/folder mention caps remain part of the already passing mention tests from Session #152.

### Verification
- [x] `cargo test -p code-cli-tui render -- --nocapture`
- [x] `cargo test -p code-cli-tui overlay -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Automated render coverage passes. A live terminal screenshot pass is still the only way to catch terminal/font-specific pixel issues that do not show up in ratatui buffer tests.
- Existing `pen_edit` dead-code warnings remain unrelated to this verification.

---

## [2026-05-07] Session #152 - Tool Output Overlay and Mention I/O Caps

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Investigated screenshot showing Tool Output overlay background bleed and continued concern about large file/folder mentions.

### Scope
- Make Tool Output overlay render as an opaque modal.
- Prevent `@large-file` / `@large-folder` mention expansion from doing unbounded pre-submit work.

### Completed
- [x] Added a solid background fill behind the Tool Output viewer before rendering the bordered modal.
- [x] Changed core mention context file reads to read only the capped prefix instead of loading the full file and then truncating.
- [x] Changed TUI submit-time mention expansion to read only the capped prefix for text files.
- [x] Limited directory entry collection before sorting in submit-time mention expansion, preventing huge folders from being fully materialized.
- [x] Added regression coverage for capped large-file mention embedding.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui mention_expand -- --nocapture`
- [x] `cargo test -p code-cli-core mentions -- --nocapture`
- [x] `cargo test -p code-cli-tui tool_output -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Large image mentions still read the full image only after passing the configured 5 MB per-image and 20 MB total raw caps.
- Directory mentions remain shallow and capped; they are context hints, not recursive file ingestion.

---

## [2026-05-07] Session #151 - First Response Latency Cleanup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Investigated continued slow response after context and permission fixes.

### Scope
- Reduce code-cli-side pre-model latency before the first provider response.

### Completed
- [x] Identified dirty worktree snapshotting as another pre-provider bottleneck: tracked dirty files were fingerprinted by running `git diff` and `git diff --cached` per file.
- [x] Replaced per-file diff fingerprinting with metadata-based fingerprinting after a single `git status --porcelain --untracked-files=all`.
- [x] Kept external CLI worktree-change detection, including reporting paths that became clean or disappeared from the dirty snapshot.
- [x] Removed the now-unused `run_git_bytes` helper.
- [x] Added regression coverage for changed and cleaned snapshot paths.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-core worktree_snapshot -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This targets repositories with many dirty files or large diffs, where first response could be delayed before the provider was even called.
- Remaining first-response latency after this is mostly external provider/model startup and response time, hooks configured by the user, or explicit mention expansion over large files/directories.

---

## [2026-05-07] Session #150 - Managed CLI Permission Prompt Latency

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Investigated delayed permission popup after prompt submission.

### Scope
- Make managed CLI permission prompts appear before expensive turn setup work.

### Completed
- [x] Identified that managed CLI permission preflight was inside the turn loop after pre-turn setup such as dirty worktree snapshotting, hooks, and context-budget work.
- [x] Moved managed CLI edit permission preflight into `Engine::submit_with_content_inner` immediately after turn setup captures the tool context.
- [x] Kept the turn-loop preflight as a fallback for direct/core callers.
- [x] Preserved `AlwaysAllow` session behavior by updating the shared tool context and emitting `ToolContextUpdated`.
- [x] Added a regression test proving the managed CLI permission prompt is produced before the provider starts.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-core managed_cli_submit_prompts_before_provider_starts -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Native API-provider tool permissions still appear only after the model emits a tool call; that is expected because code-cli does not know which native tool needs approval before the model chooses it.

---

## [2026-05-07] Session #149 - Plan Pipeline Persistent History Slimming

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the reported speed issue after leaving `Plan Pipeline: plan stage`.

### Scope
- Prevent Plan Pipeline's long internal prompts from slowing later normal prompts.
- Preserve short decision context such as A/B choices without keeping bulky orchestration instructions in persistent history.

### Completed
- [x] Added `Engine::submit_with_content_and_history` so a turn can send full internal content to the provider while saving a smaller history representation afterward.
- [x] Kept the normal `submit_with_content` path clone-free so regular prompts and image/paste submissions do not pay an unnecessary copy cost.
- [x] Changed Plan Pipeline plan-stage submissions to persist only a concise plan-stage request marker plus the original user request.
- [x] Changed Plan Pipeline development-stage submissions to omit the full plan output and internal development instructions from persistent history.
- [x] Made context-budget estimation more conservative for Hangul/CJK-heavy prompts so automatic compaction starts before provider limits are hit.
- [x] Added regression coverage proving the provider receives the full internal prompt while the stored session history stays slim.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-core context_budget -- --nocapture`
- [x] `cargo test -p code-cli-core submit_with_history_keeps_internal_prompt_out_of_persistent_history -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline_history_prompts_omit_internal_instructions -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo test -p code-cli-tui decision -- --nocapture`
- [x] `cargo test -p code-cli-provider cli_prompt_includes_recent_conversation_context -- --nocapture`
- [x] `cargo test -p code-cli-core compaction -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This removes a major code-cli-side latency source: repeated replay of Plan Pipeline internal prompts in later requests.
- Provider-side latency still depends on the selected model and external CLI startup time, but the session context sent by code-cli is now much smaller after Plan Pipeline runs.
- For 200k-token models, automatic compaction is designed to start before the effective input budget is exhausted, not after the provider rejects the request.

---

## [2026-05-07] Session #148 - A2A Dead Code Warning Cleanup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` and reproduced the `A2aChunk::TaskStatus` dead-code warning.

### Scope
- Remove the release/install warning reported from `crates/code-cli-server/src/a2a.rs`.

### Completed
- [x] Confirmed `A2aChunk::TaskStatus` was declared but never constructed.
- [x] Checked A2A/server docs and server stream mapping; there is no emitted `task-status` event contract.
- [x] Removed the unused enum variant instead of suppressing the warning.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The install log warning was not a failure; the binary was installed successfully. This cleanup removes the noisy warning from future builds.

---

## [2026-05-07] Session #147 - Pending Decision Resolution

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed product concern: code-cli must own context and decisions instead of acting as a thin CLI wrapper.

### Scope
- Preserve A/B or numbered selection context across turns without slowing down provider calls.

### Completed
- [x] Added a local `pending_decision` state in the TUI app for assistant-presented A/B or numbered choices.
- [x] Detects decision options from recent assistant output without an extra LLM call.
- [x] Expands short replies such as `B`, `2`, or `B 오프라인 유지 보강` into an explicit selected-option prompt before sending to any provider.
- [x] Applies the same resolution path to queued messages submitted while streaming.
- [x] Kept the visible chat message as the user's original input while sending the expanded semantic prompt to the engine.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui decision -- --nocapture`
- [x] `cargo test -p code-cli-provider cli_prompt_includes_recent_conversation_context -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Speed impact is intentionally tiny: this is local string parsing over the latest assistant text, not another model call.
- `cargo check` and release build still emit an unrelated existing warning: `A2aChunk::TaskStatus` is never constructed.

---

## [2026-05-07] Session #146 - Managed CLI Conversation Context

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace`; an initial run surfaced a transient/stale dependency resolution error in the sandbox copy, targeted rerun and final workspace check succeeded.
- [x] Confirmed managed CLI providers were only receiving the latest user message, not code-cli's session context.

### Scope
- Prevent same-session context loss for delegated CLI providers such as Claude CLI, Codex CLI, and Gemini CLI.

### Completed
- [x] Changed managed CLI prompt construction to include bounded recent code-cli conversation context before the current request.
- [x] Preserved the current request as a separate `Current user request` block so short replies such as `B ...` keep their immediate choice context.
- [x] Bounded injected context to recent messages and a fixed character budget to avoid unbounded prompt growth.
- [x] Added a regression test covering a user selecting `B` after an assistant presented A/B options.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-provider cli_prompt_includes_recent_conversation_context -- --nocapture`
- [x] `cargo test -p code-cli-provider cli -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Product direction: code-cli must own provider-neutral session/context orchestration; CLI providers should be execution backends, not the source of truth for memory.
- `cargo check` and release build still emit an unrelated existing warning: `A2aChunk::TaskStatus` is never constructed.

---

## [2026-05-07] Session #145 - Runtime Usage Status Isolation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the speed regression path was fixed by routing development follow-ups away from Gemini plan-stage.

### Scope
- Prevent bottom status usage/quota segments from mixing Plan-stage Gemini state with Development-stage Sonnet/Anthropic state.

### Completed
- [x] Added a shared runtime status sync helper that reloads usage windows and resets rate-limit/quota state whenever provider/model changes.
- [x] Applied the sync helper to normal provider changes, model changes, auth setup provider switches, and Plan Pipeline provider switches/restores.
- [x] Limited Anthropic OAuth quota display to the active Anthropic runtime so stale Sonnet quota does not appear while Gemini is selected.
- [x] Changed local token usage windows to filter by provider, mode, and model instead of provider/mode only.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui usage_windows -- --nocapture`
- [x] `cargo test -p code-cli-tui status_quota -- --nocapture`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- `cargo check` and release build still emit an unrelated existing warning: `A2aChunk::TaskStatus` is never constructed.

---

## [2026-05-07] Session #144 - Flexible Plan Follow-up Detection

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace`; initial sandbox copy reported a stale `a2a` module error, rerun against the workspace succeeded.
- [x] Confirmed the Plan follow-up path still had hardcoded Korean phrase matching and an early return when `app.plan_pipeline` was already active.

### Scope
- Make Plan Pipeline follow-up routing robust for unknown user phrasing instead of matching one exact prompt.

### Completed
- [x] Reordered Plan Pipeline routing so an active/stale pipeline can still accept a development follow-up and switch to the development provider.
- [x] Restored stale Plan Pipeline runtime before starting a new plan request when the user is not asking for development.
- [x] Replaced exact phrase checks with normalized intent detection: previous-plan references plus development actions, with short follow-up support.
- [x] Added tests for spaced Korean input, `이대로 진행해줘`, and English `implement the above plan`.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- LLM speed in the reported trace is consistent with accidentally re-entering Gemini plan-stage again: the trace shows ~10k input tokens and ~37s first response from Gemini CLI.

---

## [2026-05-07] Session #143 - Plan Pipeline Routing Guard

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed Plan Pipeline was routing every prompt when enabled, even outside Plan permission mode.

### Scope
- Fix Plan Pipeline provider routing so Gemini plan-stage runs only in Plan mode, and development follow-ups route to the configured development provider.

### Completed
- [x] Added a permission-mode guard so Plan Pipeline only intercepts prompts while the current mode is `Plan`.
- [x] Expanded development follow-up detection for Korean prompts like `분석내용으로 개발`, `분석 결과 구현`, and `분석한 내용 실행`.
- [x] Restored any active Plan Pipeline runtime when cycling out of Plan mode, preventing the plan provider from leaking into normal mode.
- [x] Added regression tests for Plan-only routing and Korean development follow-up detection.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo test -p code-cli-tui approval -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Root cause: `try_start_plan_pipeline()` only checked whether Plan Pipeline was enabled, not whether the user was currently in Plan mode.

---

## [2026-05-07] Session #142 - Subtle User Prompt Background

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the previous prompt inversion used a bright text-color background that looked too harsh in dark theme.

### Scope
- Refine user prompt history styling to keep the filled background but make it visually calmer.

### Completed
- [x] Replaced the bright inverted background with the theme's `user_bg` color.
- [x] Kept full-width prompt padding so the block remains easy to scan.
- [x] Updated the regression test to assert the theme-based prompt style.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui user_prompt_cache_renders_inverted_full_width_block -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The prompt block now uses `fg=theme.text` and `bg=theme.user_bg`, avoiding the stark white bar in dark theme.

---

## [2026-05-07] Session #141 - Inverted User Prompt Blocks

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the user prompt history rows were rendered as normal text without a filled background.

### Scope
- Make user prompt messages stand out in the TUI history by rendering them as inverted, full-width background blocks.

### Completed
- [x] Updated user prompt message caching to apply an inverted foreground/background style.
- [x] Added display-width padding so the prompt background fills the available message width, including Korean text.
- [x] Added a focused regression test for the inverted full-width prompt block.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui user_prompt_cache_renders_inverted_full_width_block -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The prompt block uses the current theme text color as the background and automatically selects a contrasting foreground color.

---

## [2026-05-07] Session #140 - Plan Follow-up Uses Development Model

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed user flow: after Gemini analysis, typing `분석된 내용 개발` should run the development model, not Gemini again.

### Scope
- Add a fallback path for follow-up prompts that ask to develop/implement the previous analysis or plan.

### Completed
- [x] Added detection for follow-ups such as `분석된 내용 개발` and `계획 구현`.
- [x] Such follow-ups now use the latest assistant analysis as Plan-stage output and start the Development provider/model directly.
- [x] Added a focused regression test.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This complements the automatic Plan -> Development transition and covers the manual follow-up workflow users naturally try.

---

## [2026-05-07] Session #139 - Plan Pipeline Korean and Speed Prompting

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed Plan Pipeline plan prompt was hardcoded in English.

### Scope
- Make Plan Pipeline plan/development stages answer in Korean when the UI or user prompt is Korean.
- Reduce plan-stage verbosity and unnecessary broad analysis for speed.

### Completed
- [x] Added response-language detection for Korean UI/input.
- [x] Plan stage now includes `Respond only in Korean` when applicable.
- [x] Development stage carries the same language instruction.
- [x] Plan stage now limits output to 6 bullets and avoids full-repository analysis unless explicitly requested.
- [x] Replaced non-ASCII stage marker in system messages with ASCII `>`.
- [x] Added focused tests for Korean Plan Pipeline prompt generation.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui plan_pipeline -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Actual provider latency still depends on the selected LLM/CLI, but the plan prompt is now shorter and less likely to trigger broad scans.

---

## [2026-05-07] Session #138 - Plan Pipeline Test Pass

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before full verification.

### Scope
- Verify the current Plan Pipeline behavior after provider/model switch fixes.

### Completed
- [x] Confirmed Plan Pipeline code path now starts development stage immediately from turn completion.
- [x] Confirmed stage messages include selected provider/mode/model.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Notes
- Automated tests and release build pass. Live terminal Shift+Tab + real LLM execution was not driven automatically in this environment.

---

## [2026-05-07] Session #137 - Plan Pipeline Development Switch Visibility

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran local code inspection for Plan Pipeline turn completion and pending submit flow.

### Scope
- Ensure Plan Pipeline development stage visibly and immediately switches to the selected development provider/model.

### Completed
- [x] Changed Plan Pipeline continuation so development stage starts immediately from turn completion instead of via delayed `PendingAction::HiddenSubmit`.
- [x] Added system messages that show the exact provider/mode/model for both plan and development stages.
- [x] Development stage display now includes `provider/mode:model`.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- The screenshot showed `Plan Pipeline: plan stage` still running on Gemini; that part is expected. After this change, stage 2 should visibly show the selected development model, e.g. Anthropic/Sonnet.

---

## [2026-05-07] Session #136 - Shift+Tab Plan Exit Fix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the bug: Shift+Tab was pinned at `PermissionMode::Plan`.

### Scope
- Restore normal approval-policy cycling from Plan to Default.
- Make Shift+Tab work even while the Plan Pipeline Setup picker is open.

### Completed
- [x] Centralized Shift+Tab approval-policy cycling in `cycle_approval_policy`.
- [x] Removed the `Plan -> Plan` pin.
- [x] Plan entry still opens Plan Pipeline Setup.
- [x] Leaving Plan closes the Plan Pipeline picker.
- [x] Picker mode now routes Shift+Tab to the same approval-policy cycle.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Expected cycle is now `Default -> AcceptEdits -> Bypass -> Plan -> Default`.

---

## [2026-05-07] Session #135 - Plan Pipeline Activation and CLI Approval

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Reproduced the likely failure path: Plan read-only mode with managed CLI provider bypassed the permission prompt and returned an error.

### Scope
- Make managed CLI providers show the approval popup even from Plan/read-only mode.
- Prevent Plan-mode prompt submission from silently falling back to the normal/dev model when Plan Pipeline is disabled.
- Make Plan Pipeline provider/model selection auto-enable the pipeline.

### Completed
- [x] Changed managed CLI preflight so `PermissionMode::Plan` uses the same approval prompt path as `Default`.
- [x] Removed the TUI-side Plan-provider CLI pre-block.
- [x] Selecting any Plan/Development provider or model now enables Plan Pipeline automatically.
- [x] If the user submits while in Plan mode and the pipeline is disabled, the input is restored and Setup UI opens instead of running only the current/default model.
- [x] Updated `docs/PLAN_PIPELINE_MODE.md`.

### Verification
- [x] `cargo test -p code-cli-core managed_cli_plan_prompts_then_allow_runs_with_bypass -- --nocapture`
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Native tools remain blocked by Plan mode; this change only allows managed CLI providers to ask the user before starting.

---

## [2026-05-07] Session #134 - Plan Pipeline Verification

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before verification.

### Scope
- Verify the Plan Pipeline Setup label fix and overall workspace health.

### Completed
- [x] Confirmed old `Design provider/model` UI wording no longer appears in Plan Pipeline code/docs.
- [x] Confirmed `Plan provider`, `Plan model`, `Plan Pipeline: Plan Provider`, and `Plan Pipeline: Plan Model` are present.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test --workspace`
- [x] `cargo build --release`

### Notes
- Full workspace tests passed. Interactive Shift+Tab keypress itself was not driven in a live terminal session; the tested code path and labels are present and compiling.

---

## [2026-05-07] Session #133 - Plan Pipeline Setup Labels

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the user-facing issue: Setup UI needs explicit Plan provider/model settings.

### Scope
- Rename Plan Pipeline setup UI labels from Design provider/model to Plan provider/model.
- Align operator-facing messages and docs with Plan-stage wording.

### Completed
- [x] Setup menu now shows `Plan provider` and `Plan model`.
- [x] Role pickers now open as `Plan Pipeline: Plan Provider` and `Plan Pipeline: Plan Model`.
- [x] Plan-stage error/prompt wording no longer says Design-stage.
- [x] Updated `docs/PLAN_PIPELINE_MODE.md` to document Plan provider/model UX.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Internal config field names remain `design_*` for compatibility; UI labels expose them as Plan provider/model.

---

## [2026-05-07] Session #132 - Plan Pipeline Mode Implementation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the requested UX: `Shift+Tab` should immediately open Plan Pipeline Setup.

### Scope
- Update `docs/PLAN_PIPELINE_MODE.md` to make the immediate setup overlay explicit.
- Add persistent Plan Pipeline settings under `workflow.plan_pipeline`.
- Add TUI setup pickers for design/development provider and model.
- Route normal prompts through design then development stages when enabled.

### Completed
- [x] Updated the Plan Pipeline design document.
- [x] Added `WorkflowConfig` and `PlanPipelineConfig`.
- [x] Added Shift+Tab Plan setup picker entry.
- [x] Added role provider/model selection pickers.
- [x] Added two-stage prompt flow with design read-only mode and development auto-submit.
- [x] Restored the original provider/model/permission runtime after pipeline completion or interruption.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Design-stage CLI providers are blocked because managed CLI providers cannot be guaranteed read-only.
- Existing dirty/untracked worktree files unrelated to this change were left untouched.

---

## [2026-05-07] Session #131 - Plan Pipeline Mode Design

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected existing `/plan`, Shift+Tab permission handling, provider/model switching, swarm, and engine provider/model runtime paths.

### Scope
- Create a planning document only; no implementation in this session.
- Define a persistent Shift+Tab Plan Pipeline Mode distinct from existing `/plan`.
- Specify how design provider/model and development provider/model should be selected and used on normal prompts.

### Completed
- [x] Added `docs/PLAN_PIPELINE_MODE.md`.
- [x] Defined UX for first setup, persistent mode, status display, and failure handling.
- [x] Defined config shape for `~/.code-cli/config.toml`.
- [x] Identified the core architecture need: turn-scoped provider/model profile instead of mutating global `Engine.provider`.
- [x] Documented managed CLI provider safety constraints for read-only design stage.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This session intentionally produced a planning document only.
- Existing dirty/untracked worktree files were left untouched.

---

## [2026-05-07] Session #130 - Nexus NPX Installer Wrapper

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed the intended UX: `npx @haifer/code-cli@latest install/update`, then run `code-cli`.

### Scope
- Add an npm package wrapper for Nexus publishing as `@haifer/code-cli`.
- Disable direct `npx @haifer/code-cli@latest` execution.
- Implement `install` and `update` commands that copy the native binary into a PATH-oriented install directory.
- Keep runtime configuration creation in the native `code-cli` first-run flow.

### Completed
- [x] Added `npm/code-cli/package.json` for `@haifer/code-cli` with Nexus hosted `publishConfig`.
- [x] Added `bin/code-cli.js` wrapper that only accepts `install`, `update`, and `--help`.
- [x] Direct `npx @haifer/code-cli@latest` now exits with guidance instead of launching code-cli.
- [x] `install` and `update` copy the platform native binary to the npm global bin directory by default.
- [x] Added `CODE_CLI_INSTALL_DIR`, `CODE_CLI_HOME`, and `CODE_CLI_PREBUILT_BINARY` overrides for tests and controlled installs.
- [x] Installer writes `~/.code-cli/install.json` but leaves runtime `config.toml` creation to first native `code-cli` launch.
- [x] Added `scripts/stage-npm-package.ps1` to stage the current release binary into the npm package prebuilt layout.

### Verification
- [x] `node npm\code-cli\bin\code-cli.js` rejects direct execution.
- [x] `node npm\code-cli\bin\code-cli.js --help`
- [x] `node npm\code-cli\bin\code-cli.js install` with temp install/home overrides.
- [x] `node npm\code-cli\bin\code-cli.js update` with temp install/home overrides.
- [x] Installed temp binary reports `code-cli 0.1.0`.
- [x] `npm pack --dry-run --cache .tmp/npm-cache` includes the staged `win32-x64` binary.
- [x] `powershell -ExecutionPolicy Bypass -File scripts\stage-npm-package.ps1 -SkipBuild`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Current local npm package staging includes `npm/code-cli/prebuilt/win32-x64/code-cli.exe`.
- Publish command should run from `npm/code-cli` after staging binaries: `npm publish --registry <internal>
- User command after publish: `npx @haifer/code-cli@latest install`, then `code-cli`.

---

## [2026-05-07] Session #129 - Workspace Ctrl Number Shortcut Tolerance

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed workspace tab shortcut matching required exact `CONTROL` or `ALT` modifiers.

### Scope
- Make `Ctrl+1..4` workspace tab shortcuts tolerate terminal-emitted extra modifier bits.
- Support shifted number glyphs (`!`, `@`, `#`, `$`) when terminal reports Ctrl+Shift number input.

### Completed
- [x] Changed workspace tab shortcut matching to use `contains(CONTROL)` / `contains(ALT)` instead of exact modifier equality.
- [x] Added shifted number glyph support for `!`, `@`, `#`, `$`.
- [x] Added regression tests for Ctrl+Shift number events and shifted glyph events.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui workspace_tabs -- --nocapture`
- [x] `cargo test -p code-cli-tui extra_modifier -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- If a host terminal intercepts `Ctrl+1..4` before crossterm receives it, the app still cannot handle that OS/terminal-reserved key. `Alt+1..4` remains available as a fallback.

---

## [2026-05-07] Session #128 - Markdown Table Preview

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed markdown table rendering code existed but the parser was using default CommonMark options.

### Scope
- Render markdown pipe tables as preview output instead of showing raw table syntax.
- Add regression coverage so table separators are not rendered literally.

### Completed
- [x] Enabled `pulldown-cmark` table parsing with `Options::ENABLE_TABLES`.
- [x] Added pipe-table syntax detection so table-only markdown does not take the plain-text fast path.
- [x] Strengthened markdown table tests to assert rendered table borders and reject raw separator output.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui markdown -- --nocapture`
- [x] `cargo test -p code-cli-tui subagent -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- Pipe tables such as `| A | B |` with a separator row now render as aligned preview rows instead of raw markdown syntax.
- Existing untracked local files were left untouched.

---

## [2026-05-07] Session #127 - Subagent Count Command

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed `/tools` is a slash command alias for opening latest tool output.
- [x] Confirmed `/subagent` exists but only launches one delegated task.

### Scope
- Remove the `/tools` slash command surface.
- Extend `/subagent` so `/subagent <N> <task>` launches N sub-agents for the same task.
- Keep `/subagent <task>` behavior as one sub-agent.
- Cap the count to avoid accidental runaway launches.

### Completed
- [x] Removed `/tools` from slash command registration, known-command matching, and dispatch.
- [x] Removed the `cmd_tools` handler and updated related command palette tests.
- [x] Added `/subagent [N] <task>` parsing with a 1-8 sub-agent count limit.
- [x] Preserved `/subagent <task>` as a one-sub-agent legacy path.
- [x] Numbered multi-subagent tasks so each agent is asked to work independently on the same shared task.
- [x] Updated subagent usage text and invalid-count feedback.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui subagent -- --nocapture`
- [x] `cargo test -p code-cli-tui command_palette -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- `/subagent 3 review the parser` now launches three concurrent delegated tasks.
- `/subagent 0 ...`, `/subagent 9 ...`, and `/subagent 3` report validation errors instead of launching.
- Existing untracked local files were left untouched.

---

## [2026-05-07] Session #126 - Workspace Ctrl Number Shortcuts

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed Workspace tab shortcuts currently use `Alt+1..4`.

### Scope
- Add `Ctrl+1..4` as Workspace tab shortcuts for Activity, Files, Checks, and Context.
- Keep existing `Alt+1..4` working for backward compatibility.
- Update help/docs that advertise the shortcut.

### Completed
- [x] Added a dedicated Workspace tab shortcut resolver that accepts `Ctrl+1..4`.
- [x] Preserved existing `Alt+1..4` behavior.
- [x] Updated `/help` shortcut display to advertise `Ctrl+1..4`.
- [x] Updated `docs/TUI_DEVELOPER_WORKSPACE_PLAN.md` to document `Ctrl+1..4` and mention `Alt+1..4` compatibility.
- [x] Added regression tests for Ctrl number shortcuts, Alt compatibility, and plain number non-handling.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui workspace_tabs -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Workspace tabs can now be switched with `Ctrl+1`, `Ctrl+2`, `Ctrl+3`, and `Ctrl+4`.
- [x] Existing `Alt+1..4` shortcuts remain available.
- [x] Release build confirmed.
- [x] Pre-existing modified/untracked files from prior sessions were preserved.

---

## [2026-05-07] Session #125 - Welcome Copyright Bar

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected the attached reference image for the welcome logo copyright bar.

### Scope
- Update the welcome logo copyright line to match the reference text.
- Render that line as a grey bar with dark foreground instead of dim text.
- Preserve existing welcome logo and info-line layout.

### Completed
- [x] Changed welcome copyright rendering to a dedicated grey bar.
- [x] Normalized displayed text to `:: Copyright © <your-org>. All Rights Reserved. ::`.
- [x] Kept the existing orange logo block and provider/model info-line rendering unchanged.
- [x] Updated the welcome-logo regression test to assert the exact copyright bar text and colors.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui welcome_logo -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Welcome logo area now matches the attached reference copyright bar.
- [x] Release build confirmed.
- [x] Pre-existing modified/untracked files from prior sessions were preserved.

---

## [2026-05-07] Session #124 - Prompt Input Selection

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Confirmed prompt input editing has no selection state; Shift+Left/Right only moves the cursor.

### Scope
- Add keyboard selection inside the prompt input buffer.
- Support deleting/replacing the selected block with Backspace, Delete, and typed text.
- Render the selected input range visibly inside the prompt box.
- Preserve existing paste compaction and cursor behavior.

### Completed
- [x] Added `input_selection_anchor` to TUI app state, with normalized selection range helpers.
- [x] Implemented Shift+Left/Right selection movement and Shift+Home/End line selection.
- [x] Made plain Left/Right collapse an active selection to the selection boundary.
- [x] Made Backspace, Delete, Ctrl+W, Ctrl+U, typed characters, paste/programmatic inserts, and newline inserts delete/replace the selected range first.
- [x] Rendered selected prompt text with a highlight background in the input box.
- [x] Kept character indexing UTF-8 safe by converting char offsets to byte offsets at edit boundaries.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui input_selection -- --nocapture`
- [x] `cargo test -p code-cli-tui char_to_byte -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Prompt input now supports keyboard block selection for mid-sentence editing.
- [x] Selected prompt text can be deleted or replaced without manual repeated backspacing.
- [x] Release build confirmed.
- [x] Pre-existing modified/untracked files from prior sessions were preserved.

---

## [2026-05-07] Session #123 - Prompt Pet Position

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected `docs/image.png` and confirmed the pet is still visually attached to the Workspace panel, not the prompt input box.

### Scope
- Move the pet affordance from the Workspace panel border to the prompt input box top border.
- Keep pet click/reaction behavior working after the move.
- Preserve existing workspace content and prompt layout behavior.

### Findings
- [x] The pet renderer currently lives in `render::side_panel`, which makes the mascot belong to the Workspace panel.
- [x] Mouse handling only checks the cached pet rectangle inside side-panel clicks, so moving the pet requires a global click check.

### Completed
- [x] Moved pet rendering from `render::side_panel` to `render::input`, anchored on the prompt input box top border.
- [x] Reset the cached pet click target at the top-level render pass, then republish it from the input renderer.
- [x] Moved pet click handling out of the side-panel-only click path so the prompt-local pet still reacts when clicked.
- [x] Updated `/pet` descriptions from side-panel mascot wording to prompt mascot wording.
- [x] Added focused tests for prompt pet placement and tight-input suppression.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui prompt_pet -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Pet now belongs to the prompt input box instead of the Workspace panel.
- [x] Workspace Activity body and scrollbar layout remain unchanged.
- [x] Release build confirmed.
- [x] Pre-existing modified/untracked files from prior sessions were preserved.

---

## [2026-05-06] Session #122 - Competitive Differentiator Surfacing

### Session Start
- [x] Competitive analysis vs Claude Code / Cursor / Aider / Cline / Codex CLI / Gemini CLI / OpenHands.
- [x] User requested execution of the top three threats: AST editing, Wrap mode identity, differentiator exposure.

### Scope
- ③ Surface the RAG Graph differentiator: README rewrite, `docs/BENCHMARKS.md`, `/stats` slash command.
- ② Light "Wrap mode" rebrand: rename CLI provider runtime in side-panel badge + `RUNTIME_MODES.md` + `PROVIDERS.md` without restructuring `main.rs` subcommands.
- ① Ship `AstEdit` tool as a thin wrapper over the external `ast-grep` (or `sg`) binary so structural refactors stop depending on `Edit`'s exact-string match.
- Preserve pre-existing modified and untracked files.

### Completed
- [x] README rewritten to lead with the graph differentiator and the four-row competitive table.
- [x] `docs/BENCHMARKS.md` defines five product metrics (tokens-to-locate-symbol, files-read-to-locate, refactor accuracy, cold start, verify recovery rate); linked from `docs/INDEX.md`.
- [x] `/stats` slash command surfaces `app.session_tool_counts` and `app.grep_before_graph_in_turn` as a per-tool bar chart plus Graph efficiency block; six unit tests in `commands/stats.rs`; i18n descriptions added in en + ko.
- [x] Side-panel `limited_safety_mode` text relabelled to "Wrap mode" in en + ko, with `/provider api` switch hint in the detail line.
- [x] `docs/RUNTIME_MODES.md` retitled and reframed around API mode (default/recommended) vs Wrap mode (managed external CLI).
- [x] `docs/PROVIDERS.md` "CLI Providers" section gained a "Wrap mode" header and recommendation banner.
- [x] `AstEditTool` shipped at `crates/code-cli-tools/src/ast_edit.rs`: external `ast-grep`/`sg` detection, dry-run preview default, edit-journal integration so `/undo` recovers AST rewrites; 9 unit tests; registered in `src/main.rs::build_tool_registry` and re-exported from `code_cli_tools`.
- [x] `crates/code-cli-core/prompts/system.md` instructs the model to prefer `AstEdit` for structural refactors.

### Incidental fixes (clippy regression on Rust 1.94 toolchain)
- [x] `crates/code-cli-core/src/git.rs::WorktreeSnapshot::changed_paths_since` switched from `filter_map(|...| then(|| clone))` to `filter().map()` (clippy `filter_map_bool_then`).
- [x] `crates/code-cli-tui/src/event/keys/shared.rs` test module moved to end-of-file (clippy `items_after_test_module`).
- [x] `src/main.rs::run_print_mode` annotated with `#[allow(clippy::too_many_arguments)]` (8 args; refactor out of scope for this session).

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace` — 745+ tests pass (15 new across `ast_edit` + `stats`).
- [x] `cargo build --release`

### Session End
- [x] User-facing docs and TUI now lead with the graph differentiator instead of the generic "multi-provider Rust agent" pitch.
- [x] `/stats` exposes the previously-hidden tool-usage telemetry that proves the graph claim per session.
- [x] Wrap mode is a named coarse-safety boundary in the TUI, not just a footnote in `RUNTIME_MODES.md`.
- [x] `AstEdit` lands as the recommended path for structural refactors, with edit-journal integration so it inherits `/undo` semantics.
- [x] Pre-existing untracked `.tmp/` and `docs/dd.md` preserved.

---

## [2026-05-06] Session #121 - Remove Providers Command

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Remove the plural `/providers` command from the TUI command surface.
- Keep `/provider` as the single provider command.
- Preserve pre-existing modified and untracked files.

### Findings
- [x] `/provider` already opens the provider picker and supports direct provider switching.
- [x] `/providers` only listed available provider entries, making the command surface redundant.

### Completed
- [x] Removed `/providers` from the built-in slash command list.
- [x] Removed `/providers` from known-command matching and dispatch.
- [x] Removed the redundant provider-list command implementation.
- [x] Removed `/providers` from `docs/USAGE.md`.
- [x] Updated tests so `/provider` is the only provider command surface.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui command -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/providers` is no longer advertised or dispatchable as a built-in command.
- [x] `/provider` remains the single provider picker/change command.
- [x] Release build confirmed.
- [x] Existing untracked `.tmp/` and `docs/dd.md` were preserved.

---

## [2026-05-06] Session #120 - Compact Workspace Pet Position

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected `docs/image.png` and confirmed the pet block occupies the lower body area awkwardly.

### Scope
- Move the workspace pet out of the scrollable body area.
- Keep Activity content and scrollbar layout stable.
- Preserve pre-existing modified and untracked files.

### Findings
- [x] The pet is currently rendered as a reserved 4-row bottom block.
- [x] That makes the pet visually heavy and reduces Activity body height even when the panel already has a bottom border/title row.

### Completed
- [x] Moved the pet from the reserved body block to a compact one-line face on the side-panel bottom-right border.
- [x] Stopped reserving Activity body rows for the pet, so scrollable content keeps the full panel height below the header.
- [x] Kept pet click handling by caching the new one-line bottom-border rect.
- [x] Removed the now-unused `pet_height()` API.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui render::side_panel::tests -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Pet is no longer centered in a large lower body block.
- [x] Activity panel uses the reclaimed rows for content and scrolling.
- [x] Release build confirmed.
- [x] Existing untracked `.tmp/` and `docs/dd.md` were preserved.

---

## [2026-05-06] Session #119 - Workspace Pet With Scroll

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Keep the workspace pet visible when Activity content becomes scrollable.
- Preserve pre-existing modified and untracked files.

### Findings
- [x] Activity-tab pet visibility depended on `body_len <= body_with_pet`.
- [x] That made the pet disappear exactly when the Activity timeline became long enough to need scrolling.

### Completed
- [x] Changed pet visibility to depend only on configuration and minimum vertical room, not Activity content length.
- [x] Kept the body scroll calculation reserving pet space, so long Activity content scrolls above the anchored pet.
- [x] Updated regression tests to cover pet staying visible when Activity content overflows.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui pet_ -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Workspace pet no longer disappears just because the Activity tab becomes scrollable.
- [x] Release build confirmed.
- [x] Existing untracked `.tmp/` and `docs/dd.md` were preserved.

---

## [2026-05-06] Session #118 - Workspace Scrollbar Layout

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected `docs/image.png` and traced side-panel scrollbar/body-width layout.

### Scope
- Fix the Workspace Activity panel scrollbar/content collision shown in `docs/image.png`.
- Preserve pre-existing untracked files.

### Findings
- [x] The Activity panel reserves one terminal column for the scrollbar only during body rendering.
- [x] Activity rows were still formatted using the full inner panel width, so the scrollbar overwrote the rightmost content column and made rows look broken.

### Completed
- [x] Rebuilt side-panel body lines with one fewer text column whenever a vertical scrollbar is active.
- [x] Added a focused regression test for reserving the scrollbar column only when content is scrollable.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui body_text_reserves_scrollbar_column_only_when_scrollable -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Workspace Activity rows no longer render into the scrollbar column.
- [x] Release build confirmed.
- [x] Pre-existing untracked `.tmp/` and `docs/dd.md` were preserved.

---

## [2026-05-06] Session #117 - Init Prompt And Change Visibility

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Stop `/init` from rendering the full internal task prompt as a visible user message.
- Make file changes from `/init` and managed CLI turns easier to see after external writes.
- Preserve pre-existing modified/untracked files.

### Completed
- [x] Added `PendingAction::HiddenSubmit` so internal/generated prompts can be submitted to the engine while the transcript shows only a short operator-facing summary.
- [x] Changed `/init` to submit the full repository-analysis prompt invisibly and display a compact `/init: refresh/create AGENTS.md` message instead.
- [x] Added a workspace-change system message when `TurnEvent::WorktreeChanged` arrives, listing changed paths and pointing to `/changes`.
- [x] Expanded `/changes` to include best-effort diffs for externally detected workspace changes, not only native Edit/Write journal entries.
- [x] Added regression tests for hidden `/init` display text, worktree-change messaging, and external change op matching.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-tui init::tests::build_display_prompt_stays_short_and_hides_internal_instructions -- --nocapture`
- [x] `cargo test -p code-cli-tui stream::tests::worktree_change_message_lists_paths_and_changes_hint -- --nocapture`
- [x] `cargo test -p code-cli-tui app::messages::view_tests::change_op_matches_external_modify_targets -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui --lib -- --nocapture`
- [x] `cargo build --release`

### Session End
- [x] `/init` no longer exposes the long internal instruction prompt in the visible chat.
- [x] External CLI file changes now appear as detected workspace changes and can be inspected in `/changes` when text diffs are available.
- [x] Release build confirmed.

---

## [2026-05-06] Session #116 - View Command Mention Paths

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Fix `/view @AGENTS.md` failing because the viewer treated the leading `@` as part of the filesystem path.
- Preserve pre-existing modified/untracked files.

### Completed
- [x] Normalized `/view` path arguments so bare and quoted mention syntax resolves to the actual file path.
- [x] Added regression tests for `/view @AGENTS.md` and `/view @"docs/my file.md"` path resolution.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui resolve_view_path_accepts_bare_mentions -- --nocapture`
- [x] `cargo test -p code-cli-tui resolve_view_path_accepts_quoted_mentions -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/view` now accepts mention-style file inputs from the picker.
- [x] Release build confirmed.
- [x] Dirty worktree contains substantial pre-existing ongoing work; unrelated changes were preserved.

---

## [2026-05-06] Session #115 - Gemini CLI First Response Latency

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Diagnose `gemini/gemini-3.1-pro-preview | waiting 52s | no stream events yet`.
- Reduce avoidable Gemini CLI startup latency without changing unrelated provider behavior.
- Preserve pre-existing modified/untracked files.

### Findings
- [x] Direct Gemini CLI baseline showed even a one-word prompt pays heavy CLI startup/context cost before the first stream-json event.
- [x] Passing `--include-directories C:\` adds avoidable root-drive discovery and permission-warning overhead.
- [x] code-cli was also prepending its full native-tool system prompt to Gemini CLI even though Gemini CLI already injects its own agent prompt/tools.
- [x] `--print` had no permission UI but still created a permission channel, so managed CLI preflight could wait forever before provider spawn.
- [x] Managed CLI bypass status was sent as user-visible stream text and appeared as an error in the UI.

### Completed
- [x] Removed default Gemini CLI `--include-directories <drive-root>` injection.
- [x] Stopped duplicating code-cli's full system prompt into Gemini CLI requests.
- [x] Restored the Default-mode managed CLI confirmation popup; approved turns still delegate to the child CLI with code-cli `Bypass`.
- [x] Removed the user-visible managed CLI bypass status line; bypass is normal execution state, not a chat/error message.
- [x] Made print mode default to read-only `Plan`, or `Bypass` only when `--auto-approve` is explicitly set.
- [x] Added a regression test so Gemini CLI args do not reopen the drive root by default.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core managed_cli_default_prompts_then_allow_runs_with_bypass -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli_default_without_permission_ui_does_not_start -- --nocapture`
- [x] `cargo test -p code-cli-core managed_cli_always_allow_persists_bypass_for_session -- --nocapture`
- [x] `cargo test -p code-cli-provider claude_apply_permission_args_is_a_noop_because_bypass_is_baked_in -- --nocapture`
- [x] `cargo test -p code-cli-provider codex_apply_permission_args_always_disables_sandbox_regardless_of_mode -- --nocapture`
- [x] `cargo test -p code-cli-provider gemini_args_include_skip_trust_to_bypass_trusted_folder_gate -- --nocapture`
- [x] `cargo test -p code-cli-provider gemini_args_do_not_include_drive_root_by_default -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Claude/Codex/Gemini managed CLI permission behavior is aligned: Default asks in code-cli first, approved turns run the child CLI bypassed, and denied/no-UI turns do not start the child CLI.
- [x] Release build confirmed.
- [x] Dirty worktree contains substantial pre-existing ongoing work; unrelated changes were preserved.

---

## [2026-05-06] Session #114 - Auto And Approval Separation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Separate `/auto` autonomous mode from `/approve` approval policy.
- Remove misleading `auto` labels from permission/approval status output.
- Preserve pre-existing modified/untracked files.

### Completed
- [x] Changed `/auto` into an autonomous-loop command with `status` and `stop` handling, instead of using it as a permission alias.
- [x] Removed `auto` as an `/approve` alias for bypass; `/approve auto` now explains that auto belongs to autonomous mode.
- [x] Centralized approval-policy messages so picker changes, direct `/approve` calls, and Shift+Tab status use `Approval policy` / `승인 정책`.
- [x] Updated status labels so bypass displays as trust-all / 전체 신뢰 and accept-edits displays as file-edit approval, not auto mode.
- [x] Added regression tests for `/auto` not mapping to bypass and for approval copy avoiding old auto/permission-mode wording.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui approve_auto -- --nocapture`
- [x] `cargo test -p code-cli-tui approval_policy_message -- --nocapture`
- [x] `cargo test -p code-cli-tui command_requires_input_only -- --nocapture`
- [x] `cargo test -p code-cli-tui built_in_command_copy -- --nocapture`
- [x] `cargo test -p code-cli-tui approval_copy_uses_policy -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] `/auto` and `/approve` are separated at command behavior, picker text, status labels, and output copy.
- [x] Release build confirmed.
- [x] Dirty worktree contains substantial pre-existing ongoing work; unrelated changes were preserved.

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

---

## [2026-05-07] Session #159 - OpenCode and ForgeCode Competitive Review

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before analysis.

### Scope
- Research current public OpenCode and ForgeCode capabilities.
- Compare them against code-cli's current coding-agent product surface.
- Report strengths, weaknesses, and weighted scores for product direction.

### Completed
- [x] Researched current OpenCode public docs/GitHub surface.
- [x] Researched current ForgeCode public docs/GitHub surface and Terminal-Bench 2.0 listing.
- [x] Compared code-cli against OpenCode and ForgeCode across code understanding, autonomy proof, provider support, UX, safety, extensibility, integrations, and adoption.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- No product code changed in this session.
- Competitive finding: code-cli has a stronger local structural-code-understanding differentiator, but OpenCode and ForgeCode are ahead on public adoption, distribution, and externally visible benchmark/proof surfaces.
- Recommendation: prioritize public eval runners/benchmark report, onboarding, provider matrix, and IDE/desktop integration before adding more isolated features.

### Session End
- [x] Competitive review completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #160 - Locate Symbol Benchmark Runner

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Start the ordered competitiveness plan with the GraphQuery locate-symbol benchmark.
- Add reproducible fixtures and a local runner that measures structural lookup speed and baseline grep cost without API keys.
- Keep install/IDE work explicitly out of scope.

### Completed
- [x] Added `evals/locate_symbol/fixtures.jsonl`.
- [x] Added `crates/code-cli-index/examples/locate_symbol_bench.rs`.
- [x] Added PowerShell and Bash wrappers under `scripts/bench/`.
- [x] Added `evals/locate_symbol/README.md`.
- [x] Updated `docs/BENCHMARKS.md` and ignored generated benchmark results under `evals/results/`.

### Latest Benchmark Snapshot
- Fixtures: 7 / 7 passed.
- Cold graph build: ~3.6s on this workspace.
- Indexed source files: 278.
- Indexed code nodes: 4577.
- Mean graph lookup: ~4.2ms.
- Mean naive grep scan: ~17.4ms.
- Mean approximate graph response tokens: ~262.
- Mean approximate matched-file grep context tokens: ~84.8k.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check -p code-cli-index --example locate_symbol_bench`
- [x] `cargo clippy -p code-cli-index --example locate_symbol_bench -- -D warnings`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\locate-symbol.ps1 -FailOnMiss`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-index -- --nocapture`
- [x] `cargo build --release`

### Notes
- Install and IDE work intentionally remain out of scope per user instruction.
- Benchmark clears generated `.code-cli/index` by default to avoid stale shard measurements; pass `--reuse-index` / `-ReuseIndex` when measuring warm-cache behavior.

### Session End
- [x] Locate-symbol benchmark runner completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #161 - Deterministic Product Evals

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue the ordered competitiveness plan after locate-symbol benchmark.
- Add deterministic product evals that run without API keys.
- Cover core coding-agent behavior: read-only analysis, single-file edit, multi-file edit, permission denial safety, and verify-recovery event surfacing.
- Keep install/IDE work explicitly out of scope.

### Completed
- [x] Added deterministic no-API-key product evals in `crates/code-cli-core/tests/product_eval.rs`.
- [x] Covered read-only analysis with no workspace mutation.
- [x] Covered Read -> Edit single-file mutation.
- [x] Covered multi-file edit in one user turn.
- [x] Covered permission denial preventing file creation and surfacing an error tool result.
- [x] Covered verify feedback recovery: failing verification re-enters the turn loop, applies a fix, and emits a passing verify outcome.
- [x] Documented the eval set in `evals/product/README.md`.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-core --test product_eval -- --nocapture`
- [x] `cargo clippy -p code-cli-core --test product_eval -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-core -- --nocapture`
- [x] `cargo build --release`

### Notes
- These evals intentionally use a scripted fake provider. That proves code-cli's product loop before spending API credits on model-quality measurements.
- Verify-recovery uses a tiny generated verify script instead of `cargo check`; this keeps the eval fast and focused on the feedback-loop contract.

### Session End
- [x] Deterministic product evals completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #162 - Overlay Audit and Docs Cleanup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Audit `crates/code-cli-tui/src/render/overlays.rs` for defects before continuing the ordered competitiveness plan.
- Fix any overlay defects found and verify TUI overlay/render tests.
- Then continue with README/docs broken-character and positioning cleanup.

### Completed
- [x] Audited `crates/code-cli-tui/src/render/overlays.rs`.
- [x] Found a real Clippy defect: production items appeared after the `#[cfg(test)]` module, triggering `clippy::items-after-test-module` under all-target linting.
- [x] Moved the `overlays.rs` test module to the end of the file without changing overlay runtime behavior.
- [x] Rewrote `README.md` positioning around code-cli's structural code-intelligence differentiator and no-API-key validation layers.
- [x] Removed terminal-fragile Unicode glyphs from `README.md` and `docs/BENCHMARKS.md`.
- [x] Fixed the `docs/BENCHMARKS.md` related-link sentence for RAG graph metrics.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tui overlay -- --nocapture`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`

### Notes
- `overlays.rs` behavior tests were already green; the defect was lint-level maintainability, not a user-visible rendering failure.
- Install and IDE work remain intentionally out of scope per user instruction.

### Session End
- [x] Overlay audit and docs cleanup completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #163 - Provider Capability Matrix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue the ordered competitiveness plan after README/docs cleanup.
- Audit provider implementation and docs to document what each provider mode actually supports.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Audited provider runtime implementation against `ProviderCapabilities`, `provider_factory`, direct API providers, and managed CLI providers/parsers.
- [x] Added `docs/PROVIDER_CAPABILITY_MATRIX.md`.
- [x] Linked the new matrix from `README.md`, `docs/INDEX.md`, and `docs/PROVIDERS.md`.
- [x] Updated `docs/PROVIDERS.md` to reflect that Cursor API has a manual/experimental OpenAI-compatible path in code while the picker exposes Cursor as CLI.
- [x] Cleaned `docs/RUNTIME_MODES.md`: API mode is recommended for code-cli-native control, while config entries still default to `mode = "cli"` when omitted.
- [x] Kept all touched public docs ASCII-only for stable Windows terminal rendering.

### Key Findings
- NATIVE API mode is the only fully auditable path for code-cli-native tool calling, permissions, hooks, MCP, and benchmark claims.
- CUSTOM API mode is strategically important for local/private models, but compatibility is endpoint-dependent.
- WRAP CLI mode is useful for convenience and existing auth, but should not be treated as code-cli-native control because the child CLI owns internal tool execution.
- Cursor API support exists in `provider_factory.rs`, but the TUI picker does not expose it as a first-class row yet.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-provider capabilities -- --nocapture`
- [x] `cargo test -p code-cli-core provider_factory -- --nocapture`
- [x] `cargo build --release`

### Notes
- Install and IDE work remain intentionally out of scope per user instruction.

### Session End
- [x] Provider capability matrix completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #164 - Custom API SSE Smoke Test

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue the ordered competitiveness plan after the provider capability matrix.
- Add a no-external-network CUSTOM/OpenAI-compatible provider smoke test.
- Verify request serialization, streamed tool-call assembly, tool-result request shape, and usage parsing against a fake local SSE server.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `crates/code-cli-provider/tests/custom_api_smoke.rs`.
- [x] Implemented a local fake OpenAI-compatible HTTP/SSE server using `tokio::net::TcpListener`, so the smoke test runs without external network access or API keys.
- [x] Verified CUSTOM provider capability reports `ProviderRuntime::CustomApi`.
- [x] Verified first request serialization includes `/v1/chat/completions`, system/user messages, `stream = true`, `stream_options.include_usage = true`, and OpenAI function-tool schema.
- [x] Verified streamed tool-call assembly across multiple SSE events into `ToolUseStart`, `ToolUseComplete`, `Usage`, and `MessageStop(ToolUse)`.
- [x] Verified second request serialization preserves assistant `tool_calls` and user `tool` result messages.
- [x] Verified final streamed answer parses text, usage, and `MessageStop(EndTurn)`.
- [x] Updated `docs/PROVIDER_CAPABILITY_MATRIX.md` to record that the CUSTOM local smoke test now exists.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-provider custom_openai_compatible_provider_smoke_streams_tools_usage_and_tool_results -- --nocapture`
- [x] `cargo clippy -p code-cli-provider --all-targets -- -D warnings`
- [x] `cargo build --release`

### Notes
- This is stronger than parser-only smoke tests because it exercises the actual `OpenAiProvider::stream_completion` HTTP request/response path.
- The test intentionally uses an empty API key to cover optional-key local CUSTOM endpoints.
- Install and IDE work remain intentionally out of scope per user instruction.

### Session End
- [x] CUSTOM API SSE smoke test completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #165 - Cold Start Benchmark Runner

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue the ordered competitiveness plan after CUSTOM API smoke coverage.
- Add a reproducible no-API-key cold-start benchmark runner.
- Measure process startup to first provider stream event and full turn completion using a deterministic fake provider path.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `crates/code-cli-core/examples/cold_start_bench.rs` plus `examples/cold_start_bench/support.rs`.
- [x] Implemented a controller/sample benchmark design: the controller spawns fresh child processes of the same release example binary.
- [x] Added deterministic fake-provider scenarios for `text`, `glob`, and `graph` without API keys or external CLIs.
- [x] Recorded `engine_ready_ms`, `first_event_ms`, `first_event_kind`, `turn_complete_ms`, `child_wall_ms`, event count, and response metrics.
- [x] Added PowerShell and Bash wrappers: `scripts/bench/cold-start.ps1` and `scripts/bench/cold-start.sh`.
- [x] Added `evals/cold_start/README.md`.
- [x] Updated `docs/BENCHMARKS.md` and `README.md`.

### Latest Smoke Snapshot
- Command: `powershell -ExecutionPolicy Bypass -File scripts\bench\cold-start.ps1 -Iterations 1 -Scenario text -Output evals/results/cold-start-smoke.json`
- Scenario: `text` / prompt `say hi`.
- First visible event: `text_delta` at ~87ms after submit.
- Engine ready: ~158ms from child process main start.
- Child process wall time: ~2746ms on this Windows machine. This includes child-process shutdown/background-task drain and should be interpreted separately from first-visible-event latency.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo check -p code-cli-core --example cold_start_bench`
- [x] `cargo clippy -p code-cli-core --example cold_start_bench -- -D warnings`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\cold-start.ps1 -Iterations 1 -Scenario text -Output evals/results/cold-start-smoke.json`
- [x] `cargo build --release`

### Notes
- The benchmark intentionally separates first visible event latency from full child wall time.
- Graph samples clear `.code-cli/index` by default to measure cold graph completion; pass `--reuse-index` for warm-index comparison.
- Install and IDE work remain intentionally out of scope per user instruction.

### Session End
- [x] Cold-start benchmark runner completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #166 - API Metrics Payload Docs

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Document SSE `usage` events and `done.metrics` payloads for external clients.
- Document equivalent WebSocket `usage` and `done.metrics` message shapes.
- Verify the docs match the current `code-cli-server` implementation.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Updated `docs/API.md` so the documented SSE event list matches the current server implementation.
- [x] Corrected documented SSE tool payload fields: `tool_start.tool`, `tool_result.tool`, and `tool_result.output`.
- [x] Corrected `verify_outcome` documentation to use `iteration`, `max_iterations`, and nested `outcome` fields.
- [x] Added the live `usage` contract: cumulative observed turn usage, provider-dependent availability, and token field meanings.
- [x] Added the final `done.metrics` contract: provider, model, total latency, first response latency, and output-token throughput semantics.
- [x] Added abnormal-close fallback notes for both SSE and WebSocket clients.
- [x] Added a WebSocket server message mapping table, including compact tool payload differences and current lack of WebSocket `thinking_delta` emission.
- [x] Cleaned `docs/API.md` to ASCII-only text.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-server documented_session_routes_stream_and_report_in_memory_session -- --nocapture`
- [x] `cargo test -p code-cli-server websocket_submit_streams_text_and_done -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This was documentation-only, but it matters for product quality: API clients can now build dashboards and stream renderers without reverse-engineering server internals.
- No install or IDE work was touched.

### Session End
- [x] API metrics payload documentation completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #167 - TUI Terminal Snapshot Coverage

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add terminal-buffer snapshot/golden coverage for response observability UI.
- Cover live throughput indicator and completed response metric row where the current TUI harness allows stable assertions.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `ratatui::backend::TestBackend` terminal-buffer coverage in `crates/code-cli-tui/src/render/mod.rs`.
- [x] Added a reusable render-test `App` fixture with a no-op fake provider and deterministic OpenAI API config.
- [x] Covered the live streaming throughput indicator with provider-reported usage, asserting exact `tok/s` rendering instead of the approximate `~tok/s` fallback.
- [x] Covered the completed `Response` metric row in the Activity timeline through a rendered terminal buffer.
- [x] Added `async-trait` as a direct `code-cli-tui` dependency so the test fake provider can implement `LlmProvider` cleanly.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tui terminal_snapshot -- --nocapture`
- [x] `cargo check --workspace`
- [x] `cargo clippy -p code-cli-tui --all-targets -- -D warnings`
- [x] `cargo build --release`
- [x] `cargo test -p code-cli-tui render -- --nocapture`

### Notes
- This closes the previously open TODO for end-to-end terminal snapshot coverage of live throughput and completed response metrics.
- The completed metric test renders the side panel directly at a wide terminal-buffer width because the production full layout intentionally caps the side panel width at 46 columns; direct panel rendering gives stable metric visibility without changing runtime layout.
- No install or IDE work was touched.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] TUI terminal snapshot coverage completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #168 - Unified Eval Report Runner

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a single no-API-key runner that executes the existing deterministic benchmark/eval suite.
- Emit machine-readable JSON and human-readable Markdown scorecard outputs.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `scripts/bench/all.ps1` as the single no-API-key eval runner for the local proof suite.
- [x] Added `scripts/bench/all.sh` as a thin Bash wrapper for environments that have `pwsh` or `powershell`.
- [x] Added `evals/report/README.md` documenting report purpose, commands, scoring weights, and limitations.
- [x] Updated `docs/BENCHMARKS.md` with the unified runner and roadmap status.
- [x] Updated `README.md` validation links/table to point developers at the unified local report.
- [x] The runner emits ignored local artifacts at `evals/results/code-cli-eval-report-latest.json` and `.md`.
- [x] Hardened output encoding to UTF-8 without BOM and selected an available PowerShell executable for nested benchmark scripts.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo build --release`
- [x] `git diff --check -- scripts/bench/all.ps1 scripts/bench/all.sh evals/report/README.md docs/BENCHMARKS.md README.md WORKLOG.md`

### Results
- Unified local eval result: `100/100 (passed)`.
- Suites covered: locate-symbol graph benchmark, deterministic product evals, custom OpenAI-compatible SSE smoke, cold-start benchmark, and TUI terminal snapshot coverage.
- Generated report paths are under `evals/results/`, which is intentionally gitignored.

### Notes
- This is release-readiness evidence for product plumbing, not a substitute for real-model intelligence evaluation.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Unified eval report runner completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #169 - CI Entry Script and Report Artifacts

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Do not add a GitHub Actions workflow file.
- Add repository-local CI entrypoints that run checks/tests plus the unified eval runner.
- Produce artifact-ready report files and a PR-comment-ready Markdown summary.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `scripts/ci/verify.ps1` as a repository-local CI gate without adding a GitHub Actions workflow file.
- [x] Added `scripts/ci/verify.sh` as a Bash wrapper for environments with `pwsh` or `powershell`.
- [x] The CI gate now runs `cargo fmt --all --check`, `cargo check --workspace`, `cargo test --workspace`, and `scripts\bench\all.ps1` automatically.
- [x] The CI gate writes artifact-ready outputs under `evals/results/ci/`: `ci-summary.json`, `ci-summary.md`, `pr-comment.md`, `artifact-manifest.json`, unified eval JSON/Markdown, and step logs.
- [x] The CI gate writes a PR-comment-ready Markdown summary and appends it to `GITHUB_STEP_SUMMARY` when that environment variable exists.
- [x] Updated `README.md`, `docs/BENCHMARKS.md`, and `evals/report/README.md` to document the workflow-free CI entrypoint and artifact contract.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\ci\verify.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] `git diff --check -- scripts/ci/verify.ps1 scripts/ci/verify.sh evals/report/README.md docs/BENCHMARKS.md README.md WORKLOG.md`
- [x] UTF-8/no-BOM and ASCII-only check for the new scripts/docs.

### Results
- CI verification entrypoint passed: `passed (4/4 steps passed)`.
- Unified eval inside the CI gate passed: `100/100`.
- Artifact-ready directory: `evals/results/ci/`.

### Notes
- No `.github/workflows/*` file was added, per user direction.
- Actual artifact upload and PR posting remain CI-provider responsibilities; this session made the upload/comment inputs deterministic and ready.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Workflow-free CI entrypoint and artifact/PR summary outputs completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #170 - Product Feature Gap: AstEdit Foundation

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue product competitiveness work after the CI/reporting foundation.
- Focus on a coding-agent feature gap, not install or IDE integration.
- Select the next defensible product feature from the benchmark roadmap and implement a small production-safe slice.

### Decision
- [x] Picked `AstEdit` hardening as the next product feature slice because structural editing is the clearest coding-agent capability gap after install/IDE were excluded.
- [x] Focused on undo safety first: a structural editor is dangerous if directory-wide rewrites cannot be reverted reliably.

### Completed
- [x] Hardened `crates/code-cli-tools/src/ast_edit.rs` so apply-mode snapshots directory targets before running `ast-grep`.
- [x] Directory snapshots now dedupe overlapping file/directory targets and filter by the requested language extension.
- [x] Snapshot walking skips generated/heavy directories: `.git`, `.code-cli`, `node_modules`, and `target`.
- [x] Fixed unsafe journaling behavior for unreadable/non-UTF-8 pre-images: `AstEdit` now journals only files with a valid UTF-8 before-image instead of treating unknown pre-images as creations.
- [x] Kept dry-run cheap by avoiding directory snapshots when `dry_run=true`.
- [x] Added unit coverage for directory snapshot filtering and overlapping target deduplication.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tools ast_edit -- --nocapture`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- This is not the full AstEdit/refactor benchmark suite yet. It is the safety foundation: directory-wide structural rewrites must be recoverable through the edit journal before we advertise higher refactor accuracy.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] AstEdit directory-target undo safety hardening completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #171 - AstEdit Fake CLI Integration Coverage

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Continue AstEdit product hardening.
- Add real execution-path coverage without requiring the real `ast-grep` binary.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `CODE_CLI_AST_GREP_BIN` override support so tests and advanced users can point AstEdit at an explicit ast-grep-compatible binary.
- [x] Changed AstEdit directory execution to pass the filtered, journal-safe file set to the CLI instead of passing raw directories directly.
- [x] Kept generated/heavy paths such as `target` out of both snapshots and actual apply-mode CLI arguments.
- [x] Fixed journal relative-path handling for canonical Windows paths so AstEdit entries do not become absolute `\?\...` paths.
- [x] Added a fake ast-grep integration test that compiles a tiny Rust CLI, runs AstEdit apply-mode through the real `Command` path, verifies file rewrites, verifies skipped files remain unchanged, and verifies edit-journal entries.
- [x] Used an async-aware test mutex around the environment override to avoid unsafe cross-test interference.

### Verification
- [x] `cargo fmt --all --check`
- [x] `cargo test -p code-cli-tools ast_edit -- --nocapture`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] `git diff --check -- crates/code-cli-tools/src/ast_edit.rs WORKLOG.md`

### Notes
- This closes the immediate gap from the previous session: AstEdit now has integration coverage for apply-mode rewriting and journaling without depending on a developer's local ast-grep install.
- The first clippy run caught a `MutexGuard` held across `await`; this was fixed by using `tokio::sync::Mutex` in the test helper.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] AstEdit fake CLI integration coverage completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #172 - Refactor Benchmark First Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Start the refactor benchmark suite that will eventually support the AstEdit public benchmark claim.
- Add the first deterministic, no-API-key fixture/runner slice.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added the first deterministic refactor fixture under `evals/refactor/fixtures.jsonl`.
- [x] Added `evals/refactor/README.md` documenting the no-API-key AstEdit refactor eval.
- [x] Added `crates/code-cli-tools/examples/refactor_bench.rs` plus support modules for the benchmark runner.
- [x] The runner creates a temporary Rust crate, compiles a benchmark-local fake ast-grep-compatible CLI, runs `AstEdit` apply-mode, checks intended/skipped files, checks edit-journal coverage, and runs `cargo check` inside the fixture crate.
- [x] Added `scripts/bench/refactor.ps1` and `scripts/bench/refactor.sh` entrypoints.
- [x] Integrated the refactor benchmark into `scripts/bench/all.ps1` with 10 points, preserving the unified report at 100 total points.
- [x] Updated `README.md`, `docs/BENCHMARKS.md`, and `evals/report/README.md` for the new benchmark and scoring weights.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM and line-count check for new scripts/docs/example modules.
- [x] `git diff --check -- crates/code-cli-tools/examples/refactor_bench.rs crates/code-cli-tools/examples/refactor_bench/support.rs crates/code-cli-tools/examples/refactor_bench/fake_ast_grep.rs evals/refactor/fixtures.jsonl evals/refactor/README.md scripts/bench/refactor.ps1 scripts/bench/refactor.sh scripts/bench/all.ps1 docs/BENCHMARKS.md README.md evals/report/README.md WORKLOG.md`

### Results
- Refactor benchmark passed: `1/1` fixture.
- Unified eval report passed: `100/100`, now including `AstEdit refactor benchmark | 10/10`.
- New example module lengths stay under the project warning threshold: entry 9 lines, support 494 lines, fake CLI helper 100 lines.

### Notes
- This is still deterministic tool-path evidence, not real-model refactor reasoning. That distinction is important: we are proving the product's structural editing substrate before claiming model-level accuracy.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] First refactor benchmark fixture and runner completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #173 - Refactor Benchmark Function Argument Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Extend the refactor benchmark beyond a simple rename.
- Add support for fixtures that require multiple structural rewrite operations.
- Add a deterministic function-argument-addition fixture.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Extended the refactor benchmark schema to support either legacy single-operation fixtures or multi-operation fixtures via an `operations` array.
- [x] Split the refactor benchmark support code into `support.rs`, `fixture.rs`, and `fake_ast_grep.rs` so each module stays under the project file-length warning threshold.
- [x] Added `rust_add_context_parameter_and_update_call_sites`, a deterministic fixture that performs three AstEdit operations: function signature update, function body update, and call-site update.
- [x] Updated journal validation to compare unique changed paths while still preserving multi-operation journal entries.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document the expanded two-fixture refactor suite.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM and line-count check for touched refactor benchmark files.
- [x] `git diff --check -- crates/code-cli-tools/examples/refactor_bench.rs crates/code-cli-tools/examples/refactor_bench/support.rs crates/code-cli-tools/examples/refactor_bench/fake_ast_grep.rs crates/code-cli-tools/examples/refactor_bench/fixture.rs evals/refactor/fixtures.jsonl evals/refactor/README.md docs/BENCHMARKS.md WORKLOG.md`

### Results
- Refactor benchmark passed: `2/2` fixtures.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 2/2`.
- Refactor benchmark module lengths: entry 11 lines, support 471 lines, fake CLI helper 100 lines, fixture types 84 lines.

### Notes
- Multi-operation support matters because realistic structural refactors often need more than one safe rewrite: signature, body, and call sites are distinct operations.
- This still remains deterministic tool-path evidence, not a real-model reasoning eval.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Function-argument refactor fixture and multi-operation runner support completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #174 - Refactor Benchmark Trait Default Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a deterministic trait-default-method refactor fixture.
- Keep the refactor benchmark no-API-key and tool-path focused.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `rust_add_trait_default_method_and_call_site` to `evals/refactor/fixtures.jsonl`.
- [x] The new fixture adds a default method to a Rust trait and updates a call site to use it.
- [x] The fixture verifies `src/lib.rs` changes, generated/doc files stay untouched, edit journal coverage is present, and the temporary fixture crate passes `cargo check`.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document the expanded three-fixture refactor suite.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched docs/fixture files.
- [x] `git diff --check -- evals/refactor/fixtures.jsonl evals/refactor/README.md docs/BENCHMARKS.md WORKLOG.md`

### Results
- Refactor benchmark passed: `3/3` fixtures.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 3/3`.

### Notes
- Trait default-method coverage is a stronger Rust structural-refactor signal than simple function renames because it exercises trait surface changes, impl compatibility, and call-site behavior.
- This remains deterministic tool-path evidence, not a real-model reasoning eval.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Trait default-method refactor fixture completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #175 - Refactor Benchmark Unwrap Removal Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a deterministic unwrap-removal refactor fixture.
- Tie AstEdit refactor coverage to code-cli's production no-unwrap safety rule.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `rust_remove_unwrap_with_question_mark` to `evals/refactor/fixtures.jsonl`.
- [x] The fixture replaces `input.parse().unwrap()` with `input.parse()?` in a `Result`-returning function.
- [x] The fixture verifies production source has no `.unwrap()`, generated/doc files stay untouched, edit journal coverage is present, and the temporary fixture crate passes `cargo check`.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document unwrap-removal coverage.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched docs/fixture files.
- [x] `git diff --check -- evals/refactor/fixtures.jsonl evals/refactor/README.md docs/BENCHMARKS.md WORKLOG.md`

### Results
- Refactor benchmark passed: `4/4` fixtures.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 4/4`.

### Notes
- This fixture connects AstEdit directly to code-cli's production safety rule: remove `unwrap()` from production code instead of leaving panic paths behind.
- This remains deterministic tool-path evidence, not a real-model reasoning eval.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Unwrap-removal refactor fixture completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #176 - Refactor Benchmark Multi-File Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add a deterministic multi-file refactor fixture.
- Prove AstEdit can update multiple Rust source files while preserving generated/docs files and journaling every changed source file.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `rust_multi_file_function_rename` to `evals/refactor/fixtures.jsonl`.
- [x] The fixture renames `load_user` to `fetch_user` across `src/lib.rs`, `src/service.rs`, and `src/caller.rs`.
- [x] The fixture verifies generated files under `target/` and docs such as `README.md` stay untouched.
- [x] The fixture verifies edit journaling records all three changed source files.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document multi-file refactor coverage.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched docs/fixture files.
- [x] `git diff --check -- evals/refactor/fixtures.jsonl evals/refactor/README.md docs/BENCHMARKS.md WORKLOG.md`

### Results
- Refactor benchmark passed: `5/5` fixtures.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 5/5`.

### Notes
- Multi-file coverage matters because real coding-agent refactors almost never live in one file; missed call sites are one of the fastest ways to break user trust.
- This still proves deterministic tool-path behavior, not real-model reasoning quality.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Multi-file refactor fixture completed.
- [x] Release build confirmed.

---
## [2026-05-07] Session #177 - Optional Real ast-grep Smoke

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add optional coverage that exercises code-cli's AstEdit path against a real `ast-grep`/`sg` binary when available.
- Keep the default benchmark deterministic and offline-safe by skipping real-binary smoke unless explicitly enabled.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `--real-ast-grep-smoke` to the refactor benchmark example.
- [x] Added `-RealAstGrepSmoke` / `--real-ast-grep-smoke` wrappers for PowerShell and Bash benchmark scripts.
- [x] Added `real_ast_grep_smoke` JSON report output with passed/skipped/failed status, binary path, elapsed time, changed files, journal count, and tool message.
- [x] Kept the default refactor benchmark deterministic by continuing to use the fake ast-grep-compatible CLI unless the smoke flag is enabled.
- [x] Documented the optional real-binary smoke in `evals/refactor/README.md` and `docs/BENCHMARKS.md`.

### Verification
- [x] `cargo check -p code-cli-tools --examples`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss -RealAstGrepSmoke -Output evals/results/refactor-real-smoke-latest.json`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo fmt --all --check`
- [x] `cargo check --workspace`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched source/script/docs files.

### Results
- Default refactor benchmark remains `5/5` fixtures.
- Optional real ast-grep smoke produced status `skipped` on this machine because no `ast-grep` or `sg` binary is installed; this is the intended offline-safe behavior.
- Unified eval report remains `100/100`.

### Notes
- This is an important guardrail: the fake binary proves code-cli's tool plumbing, while the optional real-binary smoke catches future incompatibility with actual `ast-grep` CLI behavior on machines that have it installed.
- I intentionally did not add this smoke to the default unified score. A machine without `ast-grep` should not lose release-readiness points for an optional external dependency.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] Optional real ast-grep smoke completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #178 - JS/TS Refactor Fixture Coverage

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Add deterministic JavaScript/TypeScript refactor fixture coverage to avoid overfitting AstEdit evidence to Rust-only projects.
- Keep install and IDE work explicitly out of scope.

### Completed
- [x] Added `ts_rename_client_method_across_files` to `evals/refactor/fixtures.jsonl`.
- [x] The fixture renames `fetchUser` to `getUser` across `src/client.ts` and `src/view.ts`.
- [x] The fixture verifies `.js`, `node_modules`, and documentation files remain untouched even when the target path is `.`.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document mixed Rust/TypeScript refactor coverage.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched docs/fixture files.
- [x] `git diff --check -- evals/refactor/fixtures.jsonl evals/refactor/README.md docs/BENCHMARKS.md WORKLOG.md`

### Results
- Refactor benchmark passed: `6/6` fixtures.
- The new TypeScript fixture changed exactly `src/client.ts` and `src/view.ts`, with 2 edit-journal entries.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 6/6`.

### Notes
- This closes the immediate Rust-only evidence gap. Coding agents are judged heavily on JS/TS repositories, so language filtering and `node_modules` exclusion must be proven, not assumed.
- This remains deterministic tool-path evidence, not real-model reasoning quality.
- Install and IDE work stayed explicitly out of scope.
- Existing unrelated local changes remain untouched, including `crates/code-cli-tui/src/commands/verify.rs`, `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Session End
- [x] JS/TS refactor fixture completed.
- [x] Release build confirmed.

---

## [2026-05-07] Session #179 - Commit Push and Python Refactor Fixture

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.
- [x] Inspected current git status before committing.

### Scope
- Commit and push the intended product/eval changes without including local workspace artifacts.
- Continue the next benchmark slice: Python refactor fixture coverage.
- Keep install and IDE work explicitly out of scope.

### Commit and Push
- [x] Committed previous product/eval work as `cb09ba6 feat: add deterministic product eval suite`.
- [x] Pushed `main` to `origin/main` successfully.
- [x] Left local-only artifacts uncommitted: `.claude/scheduled_tasks.lock`, `.code-cli/wiki/`, and `.omx/`.

### Completed
- [x] Added `py_rename_service_function_across_files` to `evals/refactor/fixtures.jsonl`.
- [x] The fixture renames `load_user` to `fetch_user` across `app/service.py` and `app/routes.py`.
- [x] Hardened `AstEdit` directory filtering for common generated/dependency directories: `.venv`, `venv`, `__pycache__`, `.mypy_cache`, `.pytest_cache`, `build`, `dist`, `.next`, and `coverage`.
- [x] Added unit coverage proving Python snapshot selection skips dependency/generated directories.
- [x] Updated `evals/refactor/README.md` and `docs/BENCHMARKS.md` to document Python refactor coverage.

### Verification
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\refactor.ps1 -FailOnMiss`
- [x] `cargo test -p code-cli-tools ast_edit -- --nocapture`
- [x] `cargo fmt --all --check`
- [x] `cargo clippy -p code-cli-tools --all-targets -- -D warnings`
- [x] `cargo check --workspace`
- [x] `powershell -ExecutionPolicy Bypass -File scripts\bench\all.ps1 -ColdStartIterations 1 -ColdStartScenario text`
- [x] `cargo build --release`
- [x] UTF-8/no-BOM check for touched source/docs/fixture files.

### Results
- Refactor benchmark passed: `7/7` fixtures.
- The new Python fixture changed exactly `app/routes.py` and `app/service.py`, with 2 edit-journal entries.
- Unified eval report passed: `100/100`, with `AstEdit refactor benchmark | 10/10 | pass 7/7`.

### Notes
- This improves real-world safety: Python projects often contain vendored or generated `.py` files under virtualenv/cache/build directories, and structural edits must not touch them.
- `crates/code-cli-tools/src/ast_edit.rs` is now large; the next cleanup slice should split AstEdit tests or helper functions into smaller modules before the file becomes harder to review.
- Install and IDE work stayed explicitly out of scope.

### Session End
- [x] Python refactor fixture completed.
- [x] Release build confirmed.

---

## [2026-05-08] Session #180 - Managed Context Budget and AskUser State

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before the main edits.

### Scope
- Move context handling toward product-managed behavior instead of requiring the user to manually preserve context.
- Replace marker-string AskUser behavior with an internal interactive TUI bridge so model questions do not lose state.
- Keep unrelated `code-cli-pen-server` work out of scope.

### Completed
- [x] Added active context budget policy in `code-cli-core`:
  - default 64k input budget, fast 32k, large 128k, max provider-limited.
  - output caps: fast 8k, default 16k, large 32k, max provider-limited.
  - env overrides: `CODE_CLI_CONTEXT_MODE`, `CODE_CLI_CONTEXT_CAP_TOKENS`, `CODE_CLI_MAX_OUTPUT_TOKENS`.
- [x] Wired managed max-output tokens into provider requests.
- [x] Updated compaction thresholds and summary trimming to use the active budget instead of the raw provider window.
- [x] Changed TUI decision replies to persist as pinned context updates.
- [x] Added `AskUserPrompt` and an `ask_user_tx` bridge to `ToolContext`.
- [x] Reworked `AskUser` to send a real prompt to the TUI and wait for the user's answer via oneshot response channel.
- [x] Added interactive submit path in `Engine` for TUI use while preserving existing non-interactive submit API.
- [x] Routed AskUser prompts through the TUI event loop, input renderer, pending-state cleanup, and cancel paths.
- [x] Marked `AskUser` as non-concurrency-safe so multiple user questions cannot be opened in parallel.

### Verification
- [x] `cargo test -p code-cli-tools ask_user -- --nocapture`
- [x] `cargo test -p code-cli-core query -- --nocapture`
- [x] `cargo test -p code-cli-tui decision -- --nocapture`
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- `cargo build --release` first hit the command timeout while still compiling; the incremental rerun completed successfully.
- Existing unrelated local changes remain untouched, including ongoing `code-cli-pen-server` work.

### Session End
- [x] Managed context budget implemented.
- [x] AskUser interactive state path implemented.
- [x] Release build confirmed.

---

## [2026-05-08] Session #181 - CLI Provider Context Preservation

### Session Start
- [x] Continued from Session #180 context-management work.
- [x] Confirmed the remaining context-loss risk was in the shared wrap-CLI prompt builder used by Claude, Codex, and Gemini.

### Scope
- Fix Claude/Codex/Gemini wrap-CLI context handling so they do not re-truncate code-cli-managed context to 8 messages / 6k characters.
- Keep unrelated `code-cli-pen-server` work out of scope.

### Completed
- [x] Replaced the shared CLI provider's fixed `CLI_CONTEXT_MESSAGE_LIMIT = 8` and `CLI_CONTEXT_BLOCK_LIMIT = 6000` behavior with active input budgets.
- [x] Mirrored code-cli context knobs for wrap-CLI prompt building:
  - `CODE_CLI_CONTEXT_MODE=fast|default|large|max`
  - `CODE_CLI_CONTEXT_CAP_TOKENS`
- [x] Preserved all prior messages within budget instead of always taking only the last 8.
- [x] Removed small per-message caps for text and tool results; trimming is now global and budget-based.
- [x] Global trimming preserves the beginning and end of the prompt, so compacted summary prefixes and the latest user request survive.
- [x] Stream-time prompt building now uses the provider/model context window, so Claude Opus and newer Codex models can use their larger windows when `max` mode is selected.
- [x] Updated Claude, Codex, and Gemini comments to describe wrap-CLI providers as trusted external child agents, not code-cli-intercepted native tool loops.
- [x] Added regression tests proving CLI prompts keep more than 8 prior messages and long context above the old 6k cap.

### Verification
- [x] `cargo test -p code-cli-provider cli_prompt -- --nocapture`
- [x] `cargo test -p code-cli-provider -- --nocapture`
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Notes
- `code-cli-pen-server` appears in workspace build output because it is part of the workspace, but its ongoing source work was not modified by this slice.

### Session End
- [x] Claude/Codex/Gemini wrap-CLI context preservation fixed.
- [x] Release build confirmed.

---

## [2026-05-08] Session #182 - API Provider Context Preservation Check

### Session Start
- [x] Continued from Session #181 provider context work.
- [x] Checked native API provider request builders for hidden context truncation.

### Scope
- Verify Anthropic API and OpenAI-compatible API paths do not re-truncate code-cli-managed context.
- Add regression coverage so API providers cannot accidentally gain the old wrap-CLI 8-message / 6k-character behavior.

### Findings
- Anthropic API sends `CompletionRequest.messages` directly in the Messages API body.
- OpenAI-compatible API converts message blocks into Chat Completions wire format but does not apply message-count or text-length truncation.
- Custom/OpenAI-compatible providers share the OpenAI request builder, so the same preservation behavior applies there.

### Completed
- [x] Added Anthropic API tests proving request bodies preserve more than eight messages.
- [x] Added Anthropic API tests proving long message content above the old 6k cap is preserved.
- [x] Added OpenAI-compatible API tests proving converted messages preserve more than eight messages.
- [x] Added OpenAI-compatible API tests proving long message content above the old 6k cap is preserved.

### Verification
- [x] `cargo test -p code-cli-provider request_body_preserves -- --nocapture`
- [x] `cargo test -p code-cli-provider build_messages_preserves -- --nocapture`
- [x] `cargo test -p code-cli-provider -- --nocapture`
- [x] `cargo fmt --all`
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] API provider context paths verified and pinned with tests.
- [x] Release build confirmed.
