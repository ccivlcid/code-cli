# code-cli Work Log

This file is the short operating log for the next session. Full historical session entries are archived in `docs/history/WORKLOG_HISTORY.md`.

---

## [2026-05-10] Session #197 - ROADMAP Document Analysis

### Session Start
- [x] Read `WORKLOG.md` current context and open TODOs.
- [x] User requested analysis of `docs/ROADMAP.md`.
- [x] `cargo check --workspace` baseline passed.

### Scope
- Analyze the roadmap document for priority quality, dependency correctness, implementation risk, and actionable sequencing.
- Do not change roadmap content unless explicitly requested.

### Completed
- [x] Analyzed `docs/ROADMAP.md` against current source and docs.
- [x] Identified that the roadmap's product direction is sound, but several "미착수" statuses are stale because `/plan`, `/subagent`, `/undo`, `/checkpoints`, `/prd`, `/breakdown`, `/model`, `/paste`, background tasks, and context package estimation already have implementation foundations.
- [x] Prepared recommended roadmap reframing: split "new capability" work from "hardening/discovery/productization" work and move R-003/R-010/R-007/R-006 statuses away from pure "미착수".

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] ROADMAP document analysis completed; no roadmap source edits made.
- [x] Release binary rebuilt successfully at `target/release/code-cli.exe`.

---

## [2026-05-09] Session #196 - TUI Layout Regression Investigation

### Session Start
- [x] Read `WORKLOG.md` current context and open TODOs.
- [x] User reported `docs/2.png` TUI UI/UX regression compared with `docs/1.png`.
- [x] Compared `docs/1.png` and `docs/2.png`; regression shows startup/banner content, duplicated message rows, right panel, and repeated bottom input/status regions where the compact queued-message layout was expected.
- [x] `cargo check --workspace` baseline passed.

### Scope
- Identify and fix the TUI layout/rendering path that caused the broken screenshot.
- Preserve existing dirty user changes unless directly required for the TUI fix.

### Completed
- [x] Confirmed `docs/2.png` shows stale-frame residue from prior input/status rows: repeated `Message queued` borders and prompt pet fragments remain after input height/layout changes.
- [x] Reviewed current TUI render/event changes around `layout_areas`, full-frame/region clears, and input-geometry redraw handling.
- [x] Confirmed the current source includes a regression test for the exact shrink case: multi-line queued input followed by single-line input must leave exactly one `Message queued` header.
- [x] Rechecked the broader layout failure: the welcome banner was being treated as permanent transcript content, and short auto-scrolled content was pinned to the top of a tall messages area instead of staying visually attached to the bottom input/status region.
- [x] Fixed welcome rendering so it behaves as an empty-state only and disappears after real chat/system messages exist.
- [x] Bottom-aligned short auto-scrolled transcripts inside the messages pane so current-turn content stays near the input box on tall terminals.
- [x] Kept the workspace side panel open by default per user request; it remains toggleable with `Ctrl+B`.
- [x] Added a submitted-prompt regression that models the actual `Enter` path state: welcome + user prompt + streaming wait tail + workspace panel + bottom input/status.
- [x] Restored the frame-wide wide-glyph continuation cleanup at the end of `ui()`, which is the streaming-time failure mode that can corrupt the response area, workspace panel, and bottom input/status together on Korean/CJK text.
- [x] Fixed the cleanup pass to scan every cell and only blank ratatui's literal-space continuation placeholders, preserving adjacent real wide glyphs.
- [x] Accounted for visual input wrapping by display width, so long single-line prompts and CJK input reserve the correct input-box height before rendering.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo test -p code-cli-tui input_box_does_not_stack_after_height_shrink -- --nocapture`
- [x] `cargo test -p code-cli-tui terminal_snapshot -- --nocapture`
- [x] `cargo check -p code-cli-tui`
- [x] `cargo test -p code-cli-tui`
- [x] `cargo build --release`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] Focused regression tests after restoring default-open workspace panel: `short_auto_scrolled_transcript_stays_above_input_on_tall_screen`, `welcome_empty_state_disappears_after_real_message`, `input_box_does_not_stack_after_height_shrink`.
- [x] Added and verified `submitted_prompt_waiting_layout_stays_contiguous`.
- [x] `cargo test -p code-cli-tui` passed with 492 tests.
- [x] Final `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo build --release` passed after the submitted-prompt regression.
- [x] Final `cargo build --release` passed after restoring default-open workspace panel.
- [x] Added and verified `streaming_frame_blanks_wide_glyph_continuations_everywhere`.
- [x] Latest `cargo test -p code-cli-tui` passed with 500 tests.
- [x] Latest `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo build --release` passed after the frame-wide streaming cleanup.

### Session End
- [x] The broken `2.png` UI/UX was a combined layout/render issue: welcome stayed in transcript, short auto-scrolled content pinned to the top of tall panes, previous-frame residue could remain after input-height changes, and streaming Korean/CJK output needed frame-wide continuation-cell cleanup after all widgets render.
- [x] Release binary rebuilt successfully at `target/release/code-cli.exe`.

## [2026-05-08] Session #194 - Context Strategy Source Review and P0 Fixes

### Session Start
- [x] Read `WORKLOG.md` current context and open TODOs.
- [x] User requested review of `docs/CONTEXT_STRATEGY.md` against source code, then approved proceeding with fixes.
- [x] `cargo check --workspace` baseline passed.

### Scope
- Compare the documented context strategy with current provider/core/TUI/server source behavior.
- Fix the highest-risk context bugs first without attempting the full future `ContextPackageEstimate` architecture.

### Completed
- [x] Reviewed `docs/CONTEXT_STRATEGY.md` and traced provider/core source behavior.
- [x] Fixed compaction empty-summary behavior: summarizer empty/whitespace output now returns an error instead of silently dropping older messages.
- [x] Added shared provider/core token estimator in `crates/code-cli-provider/src/token_estimator.rs` for text, content blocks, messages, and tool schemas.
- [x] Rewired `context_budget` and `compaction` to use the shared estimator instead of local `text.len() / 4` message/tool logic.
- [x] Rewired WRAP CLI prompt trimming to enforce the token estimate directly, so Korean/CJK text no longer overflows through a character-count budget.
- [x] Updated auto-compaction request estimates for WRAP CLI providers: native code-cli tool schemas are excluded, and Gemini CLI system prompt omission is respected.
- [x] Fixed two clippy-only issues exposed by `--all-targets`: `src/main.rs` test helper closure clone, `code-cli-server/src/a2a.rs` collapsible if, and a test mutex guard lifetime in `engine/tests.rs`.

### Verification
- [x] `cargo fmt --all`
- [x] `cargo test -p code-cli-provider -p code-cli-core`
- [x] `cargo test --workspace`
- [x] `cargo check --workspace`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo build --release`

### Session End
- [x] P0 context safety fixes completed and fully verified.
- [x] Remaining roadmap after this continuation: extend `ContextPackageEstimate` into prompt-too-long recovery diagnostics, request-construction diagnostics, health scoring, and future native external CLI context mode if added.
- [x] Continuation requested: implemented custom provider context/output overrides, OpenAI-compatible max token field selection, and Claude WRAP no-session-persistence default.
- [x] Added `ProviderEntry` config fields: `context_window`, `max_output_tokens`, `max_tokens_field`.
- [x] Custom provider defaults are now conservative: 32k context, 8k max output, `max_tokens` request field unless configured otherwise.
- [x] OpenAI/Gemini-compatible providers can opt into `max_tokens` or `max_completion_tokens` with validation.
- [x] Claude WRAP args now include `--no-session-persistence` and tests pin no `--continue`/`--resume`.
- [x] Updated `docs/CONTEXT_STRATEGY.md` implementation status.
- [x] Continuation verification: `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p code-cli-provider -p code-cli-core`, `cargo test --workspace`, `cargo build --release` all passed.
- [x] Further continuation requested: implemented save-time session trimming for oversized tool results/images while preserving live context.
- [x] Added persisted-copy sanitization for session saves: large text/tool-result blocks preserve head/tail plus omitted-byte marker; oversized images become metadata notes.
- [x] `Engine::save_session` now saves sanitized messages without mutating live in-memory context.
- [x] Added regression tests for large tool-result trimming, large image replacement, and small image retention.
- [x] Updated `docs/CONTEXT_STRATEGY.md` to mark save-time trimming implemented.
- [x] Further continuation verification: `cargo fmt --all`, `cargo test -p code-cli-core sanitize_messages`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p code-cli-core -p code-cli-provider`, `cargo test --workspace`, `cargo build --release` all passed.
- [x] Further continuation requested: implemented first `ContextPackageEstimate` unification pass for UI context display and auto-compaction.
- [x] Added `crates/code-cli-core/src/context_package.rs` with runtime-aware package estimates for native API, custom API, and WRAP CLI stateless runtimes.
- [x] Rewired `Engine::try_context_usage_breakdown` to use the package estimate instead of local provider-policy logic.
- [x] Rewired auto-compaction thresholds to use the same package estimate, including active context window and provider max-output values.
- [x] TUI context budget now displays WRAP wrapper overhead separately.
- [x] Added package-policy tests for native API, non-Gemini WRAP CLI, and Gemini WRAP CLI.
- [x] Updated `docs/CONTEXT_STRATEGY.md` with first-pass `ContextPackageEstimate` implementation status.
- [x] Final continuation verification: `cargo fmt --all`, focused context package/TUI tests, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p code-cli-core -p code-cli-tui`, `cargo test --workspace`, `cargo build --release` all passed.

## [2026-05-08] Session #193 - Context Strategy Documentation

### Session Start
- [x] Continued from headless resume/context review discussion.
- [x] User requested documentation only; no build/check run.

### Scope
- Document code-cli context ownership and fix direction across API providers, custom API, and WRAP CLI providers.

### Completed
- [x] Added `docs/CONTEXT_STRATEGY.md` with API/CLI ownership matrix, current problems, score, and prioritized roadmap.
- [x] Captured default policy: code-cli-owned context by default; external CLI native resume only as experimental.

### Verification
- [ ] Build/check intentionally not run per user direction to avoid builds.


## [2026-05-08] Session #192 - Headless Resume Command Check

### Session Start
- [x] Read `WORKLOG.md` current context and open TODOs.
- [x] Started verification of `codex exec resume last` / `claude -p ... continue`-style headless context-resume behavior.
- [x] `cargo check --workspace` rerun passed before code changes; first run had only a shell-tool timeout race after reaching `Finished`.

### Scope
- Inspect whether code-cli currently supports a headless resume/continue command shape comparable to Codex/Claude examples.
- Add code-cli-native `exec` / `exec resume` headless context persistence without changing existing `--print` one-shot behavior.

### Completed
- [x] Confirmed external CLIs support this pattern: `codex exec resume --last ...` and `claude -p --continue ...` / `claude -p --resume ...`.
- [x] Confirmed code-cli previously had TUI `/resume` and server session loading, but no headless CLI resume subcommand.
- [x] Added `code-cli exec "prompt"` for persisted headless sessions.
- [x] Added `code-cli exec resume last "prompt"`, `code-cli exec resume --last "prompt"`, and `code-cli exec resume <session-id> "prompt"`.
- [x] Kept `code-cli --print -p "prompt"` as one-shot/no session persistence.
- [x] Updated README run table with headless exec/resume examples.

### Verification
- [x] `cargo check --workspace` passed before code changes.
- [x] `rustfmt src/main.rs`
- [x] `git diff --check -- src/main.rs README.md WORKLOG.md`
- [ ] Build/check after code changes intentionally skipped by user request ("??? ????").


## [2026-05-08] Session #191 - Tauri Phase B Step 2 Spike

### Session Start
- [x] Recovered from terminal disconnect; identified in-flight Tauri scaffold work via `.code-cli/specs`, `crates/code-cli-pen-shell/`, and `crates/code-cli-tools/src/dashboard.rs`.
- [x] Confirmed Steps 1-4 of `docs/PEN_TAURI_PLAN.md` were already implemented in code but unverified end-to-end.

### Scope
- Run the §7 Step 2 spike from `docs/PEN_TAURI_PLAN.md`: open the Tauri webview against the vendored pen-pwa and confirm WS register.
- Lock the spike result in tests + docs without committing.

### Completed
- [x] Added `crates/code-cli-pen-server/examples/serve.rs` so the spike has a single-purpose entry the README promises.
- [x] Allowed `http://127.0.0.1:*` / `http://localhost:*` in `crates/code-cli-pen-shell/capabilities/default.json` so bundled `@tauri-apps/api` event listeners stop tripping ACL deny.
- [x] `crates/code-cli-pen-server/src/static_assets.rs::serve_root` now sniffs the `Upgrade` header and dispatches into `ws::handle_socket`, fixing the long-standing mismatch where the vendored pen-pwa opens `ws://host:port/` but the Rust port only accepted `/ws`.
- [x] Made `ws::handle_socket` `pub(crate)` for the cross-module dispatch.
- [x] Added regression `ws_upgrade_at_root_path_succeeds_for_vendored_pwa` in `crates/code-cli-pen-server/tests/ws.rs`.
- [x] Refreshed `crates/code-cli-pen-shell/README.md` status table + spike findings, and updated `docs/PEN_TAURI_PLAN.md` §11 with the Step 2 outcome.

### Verification
- [x] `cargo check -p code-cli-pen-shell`
- [x] `cargo check -p code-cli` (default features)
- [x] `cargo check -p code-cli --features tauri`
- [x] `cargo build -p code-cli-pen-server --example serve`
- [x] `cargo build -p code-cli-pen-shell --bin code-cli-pen-shell-test`
- [x] `cargo test -p code-cli-pen-server --tests` (all suites green; new root-WS test included)
- [x] End-to-end: pen-server bound on 127.0.0.1:9515 + Tauri webview spawned; `/health` flipped from `no_app` to `{status: "ok", token: "..."}` within ~2s of window appearing.
- [ ] Manual UX checks remaining (canvas input, clipboard, file picker, `window.open` routing, DevTools) — user to drive inside the live webview.

### Session End
- [x] Step 2 spike verified end-to-end; Steps 1-4 of `docs/PEN_TAURI_PLAN.md` confirmed working.
- [x] Two structural fixes (capability remote URLs, root WS upgrade dispatch) recorded in `crates/code-cli-pen-shell/README.md` and `docs/PEN_TAURI_PLAN.md`.
- No commits made this session per user instruction.

---

## [2026-05-08] Session #190 - Context Usage Breakdown UI

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Confirmed current build caveat from previous session: full workspace check is blocked by unrelated `code-cli-pen-shell` Tauri icon setup.

### Scope
- Make status-bar context usage less confusing after fresh session start.
- Show detailed context breakdown in the Workspace Context side panel.
- Estimate context from the actual provider payload boundary, especially WRAP CLI providers.

### Completed
- [x] Added core request-token breakdown and provider payload policy.
- [x] Render compact `ctx` and message-token information in the status bar.
- [x] Render detailed context breakdown in the Context side panel.
- [x] Verified targeted builds/tests and recorded results.

### Verification
- [x] `rustfmt --check` on changed Rust files.
- [x] `cargo test -p code-cli-core context_usage -- --nocapture`
- [x] `cargo test -p code-cli-core request_estimate_includes_system_prompt_and_tools -- --nocapture`
- [x] `cargo test -p code-cli-tui context_status_segment -- --nocapture`
- [x] `cargo test -p code-cli-tui context_budget_labels -- --nocapture`
- [x] `cargo check -p code-cli-core -p code-cli-tui`
- [x] `cargo build --release -p code-cli`
- [ ] `cargo fmt --all --check` still reports an unrelated formatting diff in `crates/code-cli-tools/src/dashboard.rs`.
- [ ] `cargo check --workspace` remains blocked by unrelated `crates/code-cli-pen-shell` Tauri icon setup.

### Session End
- [x] Context usage now distinguishes actual provider payload from raw base prompt/tool registry estimates.
- [x] Status bar and Workspace Context panel expose enough detail to explain fresh-session `ctx` usage.

---

## [2026-05-08] Session #189 - Product HTML Slide Revision

### Session Start
- [x] Reviewed the existing HTML deck after user feedback that design was breaking and features were missing.
- [x] Rechecked project feature surfaces from README/docs and TUI slash-command registry.

### Scope
- Fix broken/awkward slide layout in `.tmp/code-cli-product-html/index.html`.
- Expand product-introduction content so code-cli capabilities are represented more completely.
- Keep unrelated workspace changes untouched.

### Completed
- [x] Rebuilt the deck as 12 slides covering product map, entrypoints, graph-first lookup, tools/permissions, context/memory/sessions, slash commands, pen-edit, agent workflows, integrations/extensions, verification/recovery, and product direction.
- [x] Added/updated visual assets for feature map, tool safety, agent workflows, integrations, command palette, and north-star positioning.
- [x] Reduced title scale and shortened long headings to avoid broken Korean line wrapping.
- [x] Fixed command visual text clipping.

### Verification
- [x] Regenerated slide assets with `generate-assets.mjs`.
- [x] Verified every referenced HTML image exists.
- [x] Rendered key slides with Playwright through a temporary localhost server.
- [x] `cargo build --release`

### Session End
- [x] Revised HTML product introduction deck is ready for browser refresh.
- [x] Release build confirmed.

---

## [2026-05-08] Session #188 - Interview Resume, Speed, Popup Fix

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Stop `/interview <idea>` from accidentally resuming stale generated draft files.
- Reduce first-question latency by avoiding unnecessary existing-draft ingestion.
- Make the interview popup reliably appear for option-style and Korean questions.

### Completed
- [x] Changed plain `/interview <idea>` to create the next available draft path instead of implicitly resuming stale generated specs.
- [x] Kept resume support only for explicit `.code-cli/specs/deep-interview-*.md` target paths.
- [x] Reduced resume excerpt size and tightened the interview prompt to avoid fresh-turn writes, hidden instruction leakage, and unnecessary first-question repo/draft reads.
- [x] Hardened interview popup extraction for Korean and option-style questions that do not end with `?`.
- [x] Dropped Gemini CLI thought/thinking/reasoning stream-json events before they reach chat output.

### Verification
- [x] `cargo test -p code-cli-tui interview -- --nocapture`
- [x] `cargo test -p code-cli-provider gemini_parser -- --nocapture`
- [x] `cargo test -p code-cli-tui terminal_snapshot_shows_interview_prompt_overlay -- --nocapture`
- [x] `cargo test -p code-cli-tui extract_interview_prompt -- --nocapture`
- [x] `cargo check -p code-cli-provider -p code-cli-tui`
- [x] `cargo build --release -p code-cli`
- [ ] `cargo check --workspace` is currently blocked by unrelated `crates/code-cli-pen-shell` Tauri setup: missing `icons/icon.ico`.

### Session End
- [x] Interview resume/speed/popup fixes completed for the main code-cli binary.
- [x] Targeted release build confirmed for `code-cli`.

---

## Current Status

- Date: 2026-05-08
- Workspace: `C:\project\code-cli`
- Build health: `cargo check -p code-cli-core -p code-cli-tui` passed for the context UI changes; full workspace is currently blocked by unrelated `crates/code-cli-pen-shell` missing `icons/icon.ico`.
- Release build: `cargo build --release -p code-cli` passed after the context UI changes.
- Dirty workspace note: unrelated local changes already existed and were left untouched (`.gitignore`, `crates/code-cli-tools/src/pen.rs`, `crates/code-cli-tui/src/actions/mod.rs`, `crates/code-cli-tui/src/commands/pen_edit.rs`, plus local artifact directories).

## Open TODO

- Keep `WORKLOG.md` concise: current status, active session, recent summary, and next actions only.
- Move completed detailed session logs into `docs/history/WORKLOG_HISTORY.md` instead of letting this file grow unbounded.
- Before ending any code-change session, run `cargo build --release` and record the result here.

---

## [2026-05-08] Session #187 - Worklog Cleanup

### Session Start
- [x] Read `WORKLOG.md` current context.
- [x] Checked current TODO items in `WORKLOG.md`.
- [x] Ran `cargo check --workspace` successfully before editing.

### Scope
- Turn root `WORKLOG.md` into a short operating log.
- Preserve the full historical log without data loss.
- Avoid touching unrelated dirty workspace files.

### Completed
- [x] Archived the previous full `WORKLOG.md` into `docs/history/WORKLOG_HISTORY.md`.
- [x] Replaced root `WORKLOG.md` with a concise current-status log.
- [x] Added a standing TODO to keep detailed completed sessions in the history file.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

---

## Recent Session Summary

### Session #186 - Interview Prompt Popup
- Added a focused TUI popup for `/interview` questions while preserving normal input submission.
- Verified with `cargo check --workspace`, targeted `code-cli-tui` interview/render tests, and `cargo build --release`.

### Session #185 - Product Introduction Slide Deck
- Built the HTML product-introduction deck under `.tmp/code-cli-product-html/index.html`.
- Included `/pen-edit`, code-cli context handling, slash commands, provider modes, trust loop, and eval positioning.
- Release build was confirmed after that session.

### Session #184 - TUI UI/UX Assessment
- Improved collapsed workspace rail visibility, Plan Pipeline label localization, status detail rendering, and tiny-terminal overlay hints.
- Broad TUI render, overlay, permission, input, and Plan Pipeline tests passed.

### Session #183 - Plan Pipeline Context Setup Check
- Verified Plan Pipeline prompt/history separation and Gemini-plan to Claude-development handoff behavior.
- Added regression coverage for development prompt context handling.

---

## History

- Full archived log: `docs/history/WORKLOG_HISTORY.md`
- Architecture reference: `docs/ARCHITECTURE.md`
- Usage reference: `docs/USAGE.md`

---

## [2026-05-08] Session #195 - Context CLI/API Audit

### Session Start
- [x] Read `WORKLOG.md` current context and open TODOs.
- [x] User requested a source-level audit of context handling across CLI and API/server paths.
- [x] `cargo check --workspace` baseline passed.

### Scope
- Analyze how code-cli preserves conversation context across TUI, headless CLI, and API/server entrypoints.
- Identify context-management risks, score current quality, and explain findings clearly.

### Completed
- [x] Mapped context ownership through `Engine`, provider request building, WRAP CLI prompt packing, TUI/headless persistence, and server session routes.
- [x] Identified current strengths: shared `ContextPackageEstimate`, shared token estimator, auto-compaction, prompt-too-long recovery, and save-time session sanitization.
- [x] Identified remaining risks: API sessions are mostly in-memory/manual-save, raw `/api/ws` is connection-local, WRAP CLI internal tool evidence is not persisted into replayable history, save-time sanitization loses full large artifacts on resume, and API active budget defaults to a conservative 64k cap.

### Verification
- [x] `cargo check --workspace`
- [x] `cargo build --release`

### Session End
- [x] Context CLI/API audit completed; no source code changes beyond this work-log entry.
