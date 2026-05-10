# TUI Developer Workspace Plan

> Goal: make the TUI useful as a development cockpit, not just a chat log.

This document records the current TUI structure, the main usability gaps for
coding work, and a staged plan for adding a right-side workspace panel that
shows what the AI touched, what is running, and what needs attention.

## Status

The implementation plan has been validated by a 3-iteration planning consensus
review (Planner, Architect, Critic). The final approved plan is
**Option C**, recorded in the [Implementation Plan](#implementation-plan)
and [ADR](#architecture-decision-record) sections below. The earlier
"Phased Implementation" sketch was replaced because it overlooked the
`current_response` data-model coupling and the `update_msg_cache` width
invalidation bug. See [Risks and Constraints](#risks-and-constraints) for
the corrected analysis.

### Current Implementation

The TUI now has a product-facing right-side Workspace panel rather than a
minimal shell. It is enabled by default on wide terminals and auto-hidden when
there is not enough horizontal space for the transcript.

Implemented capabilities:

- Real layout split with message-pane-width cache invalidation.
- `Ctrl+B` toggles the Workspace panel.
- `Ctrl+1..4` jumps to `Activity`, `Files`, `Checks`, and `Context` (`Alt+1..4` remains supported).
- `Alt+[` / `Alt+]` moves between Workspace tabs.
- `Activity` shows current and recent tool activity from stream events.
- `Files` shows current-turn file activity extracted from tool inputs.
- `Checks` tracks detected check/build/test commands and their result state.
- `Context` shows provider, model, permission mode, cwd, session tokens, cost,
  theme, and queued-message state.
- Mouse selection copy is clamped to the message pane and shows a transient
  copy toast.

The Workspace panel data is now collected from `TurnEvent` handling into
`WorkspaceState`; render code does not execute shell commands or inspect the
filesystem. Completed transcript rendering still keeps the legacy marker path
for visual compatibility, so the remaining hardening work is to migrate
completed assistant messages to structured tool events and add renderer golden
tests.

## Current TUI Structure

The TUI is organized around a single vertical layout:

```text
messages
input
status
```

Main modules:

| Area | File | Current responsibility |
|------|------|------------------------|
| Top-level layout | `crates/code-cli-tui/src/render/mod.rs` | Splits terminal into messages/input/status and renders overlays |
| Conversation | `crates/code-cli-tui/src/render/messages.rs` | Cached message rendering, markdown wrapping, scroll offset |
| Streaming | `crates/code-cli-tui/src/render/streaming.rs` | Lightweight live rendering, thinking tail, active tool line |
| Input | `crates/code-cli-tui/src/render/input.rs` | Prompt box, multiline scroll, cursor, history search |
| Status bar | `crates/code-cli-tui/src/render/status.rs` | cwd/tool/model/provider/permission/cost/context summary |
| Overlays | `crates/code-cli-tui/src/render/overlays.rs` | Permission prompt, slash menu, picker, jump-to-bottom pill |
| Tool display | `crates/code-cli-tui/src/tools_display.rs` | Completed assistant content, tool collapse/expand, diff-ish lines |
| Stream state | `crates/code-cli-tui/src/stream.rs` | `TurnEvent` handling, tool start/result, usage, turn completion |
| Input events | `crates/code-cli-tui/src/event/keys.rs` | Normal/streaming/menu/picker/permission key handling |
| Mouse events | `crates/code-cli-tui/src/event/mouse.rs` | Scroll, selection, clipboard copy |
| App state | `crates/code-cli-tui/src/app.rs` | Shared state backing all render/event modules |

The current UI is strongest at:

- Showing a compact chat transcript.
- Rendering markdown/code output without expensive full rendering during streaming.
- Collapsing tool output with `Ctrl+O`.
- Handling multiline input, slash commands, permissions, and selection.

For development work, the missing piece is a persistent "what changed / what is
running / what failed" surface. At the moment that information is mixed into
the conversation stream and the status bar.

## Main Usability Gaps

### 1. AI activity is hard to scan

Tool events are rendered inside the chat transcript. This works for a short
turn, but a development turn often reads many files, edits several files, and
runs checks. The user has to scroll the conversation to answer basic questions:

- Which files did the AI read?
- Which files did it edit or create?
- What command is still running?
- Which command failed?
- What should I inspect next?

### 2. The status bar carries too many jobs

The status bar currently mixes cwd, active tool, model/provider, permission
mode, session time, context usage, and cost. It has a priority cascade for
narrow terminals, but it is still a one-line summary. Development work needs
more structured state than one line can provide.

### 3. Tool output has no durable workspace view

The completed assistant message can summarize tool use, but there is no stable
right-side "turn timeline" that stays visible while the main transcript moves.

### 4. Selection copy has no feedback

Mouse selection copies to clipboard silently. A short transient message such as
`copied 1055 chars to clipboard` would reduce uncertainty without polluting the
chat history.

### 5. Transcript search is missing

History search exists for input history, but there is no search over the
conversation transcript. For coding, searching previous errors, filenames, or
function names is a high-value workflow.

### 6. Slash menu is prefix-only

The slash command menu currently uses prefix matching. It should become more of
a command palette: fuzzy matching, argument templates, and grouped command
categories.

## Proposed Right Panel

Add an optional right-side panel named `Workspace` or `Activity`.

It should not duplicate the chat. It should show development state extracted
from turn events and local TUI state.

```text
+--------------------------------------------------+----------------------+
| messages                                         | Activity             |
|                                                  | Current              |
| assistant/user transcript                        |   Bash cargo test    |
|                                                  |                      |
|                                                  | Files                |
|                                                  |   M render/input.rs  |
|                                                  |   R render/mod.rs    |
|                                                  |                      |
|                                                  | Timeline             |
|                                                  |   Read streaming.rs  |
|                                                  |   Edit input.rs      |
|                                                  |   Test passed        |
+--------------------------------------------------+----------------------+
| input                                                                   |
+-------------------------------------------------------------------------+
| status                                                                  |
+-------------------------------------------------------------------------+
```

### Responsive behavior

| Terminal width | Behavior |
|----------------|----------|
| `>= 130` columns | Show right panel if enabled |
| `100..129` columns | Show compact rail or narrower panel |
| `< 100` columns | Hide panel by default; allow toggle |

Initial implementation should use only two states:

- Wide enough: show full panel.
- Too narrow: hide panel.

Compact rail can be a later improvement.

### Suggested tabs

The panel can start as one combined `Activity` view. Later it can become tabbed.

| Tab | Purpose |
|-----|---------|
| `Activity` | Current tool, recent timeline, latest warnings |
| `Files` | Files read/edited/created during the current turn |
| `Tests` | Recent `cargo check/test/clippy/build` commands and pass/fail |
| `Context` | model, provider, permission mode, cwd, session time, context usage |
| `Diff` | Later: selected file's concise diff summary |

Do not implement `Diff` first. It requires more careful data modeling and can
easily become noisy.

## MVP Scope

The consensus-approved MVP is split into three independently mergeable PRs.
PR #2 alone delivers visible value; PR #3 completes the data-model
separation that the original plan overlooked. See
[Implementation Plan](#implementation-plan) for the full breakdown.

1. **PR #1** — clipboard copy toast (no panel work).
2. **PR #2** — side panel shell + cache-key fix + minimal Activity widget
   showing the currently running tool.
3. **PR #3** — `current_response` decoupling, `tool_events` data model,
   Tasks/History tabs, and 6 snapshot tests.

## Data Model

Add small, render-oriented state to `App`.

Suggested types:

```rust
pub(crate) enum SidePanelTab {
    Activity,
    Files,
    Tests,
    Context,
}

pub(crate) enum ActivityStatus {
    Running,
    Success,
    Error,
    Info,
}

pub(crate) struct ActivityItem {
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(crate) status: ActivityStatus,
    pub(crate) started_at: Option<std::time::Instant>,
    pub(crate) finished_at: Option<std::time::Instant>,
}

pub(crate) enum FileAction {
    Read,
    Edit,
    Write,
    Other,
}

pub(crate) struct FileActivity {
    pub(crate) path: String,
    pub(crate) action: FileAction,
    pub(crate) count: u32,
    pub(crate) last_status: ActivityStatus,
}

pub(crate) struct Toast {
    pub(crate) message: String,
    pub(crate) expires_at: std::time::Instant,
}
```

Suggested `App` fields:

```rust
pub(crate) side_panel_visible: bool,
pub(crate) side_panel_tab: SidePanelTab,
pub(crate) activity_items: Vec<ActivityItem>,
pub(crate) file_activity: Vec<FileActivity>,
pub(crate) last_check_result: Option<ActivityItem>,
pub(crate) toast: Option<Toast>,
```

Keep bounded lists:

- `activity_items`: last 50.
- `file_activity`: current turn plus last completed turn if useful.
- `toast`: one active toast only.

## Event Sources

### Tool start

Update in `crates/code-cli-tui/src/stream.rs::handle_tool_start`.

Record:

- `active_tool`
- `ActivityItem { status: Running }`
- file path or command extracted from tool input
- file activity for `Read`, `Edit`, `Write`
- test command if the tool is `Bash`

Path extraction should mirror `format_tool_start`:

- `file_path`
- `path`
- `command`
- `pattern`
- `url`
- `query`

### Tool result

Update in `crates/code-cli-tui/src/stream.rs::handle_tool_result`.

Record:

- active item success/error
- elapsed time
- short result summary
- last check result for commands matching:
  - `cargo check`
  - `cargo test`
  - `cargo clippy`
  - `cargo build`

### Turn start

Update in `normal_submit` and alias submit paths:

- clear current-turn file activity
- keep recent global timeline if desired
- clear stale active command

### Turn complete / disconnect / cancel

Update in `handle_turn_complete`, `handle_stream_disconnected`, and
`cancel_streaming`:

- mark running items as complete/interrupted
- clear active tool
- keep panel data visible for post-turn review

### Clipboard copy

Update `crates/code-cli-tui/src/event/mouse.rs`.

Change `copy_selection_to_clipboard` so it returns `Option<usize>`:

```rust
fn copy_selection_to_clipboard(sel: &TextSelection, terminal: &mut Term) -> Option<usize>
```

Then set:

```rust
app.toast = Some(Toast {
    message: format!("copied {} chars to clipboard", count),
    expires_at: std::time::Instant::now() + std::time::Duration::from_secs(2),
});
```

Render the toast in overlays or status.

## Render Plan

### New module

Add:

```text
crates/code-cli-tui/src/render/side_panel.rs
```

Responsibilities:

- `render_side_panel(f, app, area)`
- render tab header or title
- render current action
- render files
- render timeline
- render last check result
- all truncation should be width-aware

### Layout change

Change `crates/code-cli-tui/src/render/mod.rs`.

Current:

```rust
Vertical:
  messages
  input
  status
```

Proposed:

```rust
Vertical:
  content
  input
  status

content:
  if side panel visible and width >= 130:
    Horizontal:
      messages
      side_panel
  else:
    messages
```

Suggested width:

```rust
let side_width = 38u16.min(area.width / 3).max(30);
```

Use a fixed right panel width only when enough space remains for messages.
Messages should never shrink below about 80 columns.

### Toast rendering

Add `render_toast(f, app, messages_area)` in `overlays.rs` or a new
`notifications.rs`.

Placement:

- Above the input box.
- Centered horizontally inside the messages area.
- One line high.

The toast should not be a chat message.

## Keybindings

Recommended:

| Key | Action |
|-----|--------|
| `Ctrl+B` | Toggle side panel |
| `Ctrl+O` | Keep existing tool collapse toggle |
| `Tab` | Keep current menu/picker behavior; later use for panel tabs only when focus is in panel |
| `[` / `]` with Ctrl or Alt | Later: side panel tab previous/next |

Avoid stealing common editing keys from the input path.

## Visual Rules

The right panel should be quiet and dense.

- Do not show long prose.
- Use one line per file/activity item.
- Truncate from the left for paths so filenames remain visible.
- Use status symbols/colors sparingly:
  - running: dim/accent
  - success: success color
  - error: error color
  - read-only: dim
- Keep timestamps compact: `800ms`, `2.1s`, `1m04s`.
- Use the active theme (`clr()`) and avoid new hardcoded white text.

Example:

```text
Activity

Current
  Bash cargo clippy -p code-cli-tui
  4.2s

Files
  R render/streaming.rs
  M render/input.rs
  M event/mouse.rs

Checks
  ok cargo test -p code-cli-tui 15/15

Timeline
  Read streaming.rs
  Edit input.rs
  Bash cargo test
```

## Implementation Plan

The original plan listed five phases mapped one-to-one to features. The
consensus review collapsed them into three sequential PRs because the
real constraints are:

- The `current_response: String` (`stream.rs:62`) couples chat text and
  tool events. Adding a side panel that reads from this string is a
  parallel parser, not a separation. Decoupling is therefore part of the
  workspace work, not a follow-up.
- `update_msg_cache` (`render/messages.rs:15-21`) keys the cache on
  `terminal_width`. Toggling the side panel shrinks the messages area
  but leaves `terminal_width` unchanged — the cached lines are wrapped
  for the wrong width, producing visible cuts and gaps. The cache key
  must use the actual post-layout message pane width in PR #2 or the
  panel ships broken.
- `tools_display.rs` is already 380 lines. PR #3 must split it into a
  module to stay under the 500-line file hook.

PR sequencing is therefore:

| PR | Goal | LOC | Risk |
|---|---|---|---|
| #1 | Toast | ~80 | Low — isolated change |
| #2 | Side panel shell + cache fix + minimal Activity | ~130 | Medium — cache-key change touches every cached message |
| #3 | Data-model decoupling + Tasks/History + tests | ~450 | High — marker parser migration with snapshot coverage |

### PR #1 — Toast (~80 LOC)

**Files**: `app.rs`, `render/toast.rs` (new), `event/mod.rs`,
`event/mouse.rs`.

**Tasks**:

1. Add `Toast { message: String, expires_at: Instant }` and
   `app.toast: Option<Toast>`. A `level` enum is intentionally omitted
   for now (YAGNI; reintroduce in PR #3 if Activity success/error
   coloring needs it).
2. Change `copy_selection_to_clipboard` (`event/mouse.rs:80-112`) to
   return `Option<usize>`. On `Some(n)` set
   `app.toast = Some(Toast { message: format!("copied {n} chars"), … })`.
3. Render the toast in `render/toast.rs` as a one-line overlay above
   the input box, centered horizontally inside the messages area.
4. Expire the toast inside the existing event loop tick
   (`event/mod.rs:55-65`). When the toast expires, clear `app.toast`
   and set `dirty = true` so the stale overlay is removed even if no
   keyboard or mouse event arrives. No new task or timer.

**Done when**:

- Drag-selecting and releasing produces a "copied N chars" toast.
- Toast disappears after ~3 seconds without entering `app.messages`,
  including when the terminal is otherwise idle.
- One TestBackend golden snapshot for the rendered toast is checked in.

### PR #2 — Side Panel Shell + Cache Fix + Minimal Activity (~130 LOC)

**Files**: `app.rs`, `render/side_panel.rs` (new), `render/mod.rs`,
`render/messages.rs`, `event/keys.rs`.

**Tasks**:

1. Add `WorkspaceState { side_panel_visible: bool, active_tab: Tab }`
   to `App`. Default `side_panel_visible` to `false`.
2. **Cache key fix (CRITICAL)**: change the message render cache so it keys on
   the actual message pane width:
   `(messages_area_width: u16, tools_collapsed: bool)`.
   `side_panel_visible` can be stored for clarity or debugging, but it must not
   be treated as a substitute for the real width. The current call flow runs
   `update_msg_cache(app)` before `render::ui` computes the layout split, so PR
   #2 must either:
   - compute the content/message split before cache update and pass
     `messages_area_width` into `update_msg_cache`, or
   - move cache update into `render_messages(f, app, messages_area)` where
     `messages_area.width` is already known.

   Without this fix the panel ships visibly broken on toggle.
3. Add a horizontal split inside the content area when the panel is
   visible and the terminal is wide enough (≥130 columns); fall back to
   the existing single-pane layout otherwise. Keep the messages area at
   ≥80 columns; if not possible, force-hide the panel.
4. Render a minimal Activity "Current" section using fields that
   already exist on `App` — no data-model change:
   - `active_tool` + `tool_start_time` → "Running: Bash · 3.2s"
   - `turn_tool_counts` → "This turn: Bash×2, Read×5"
   - `model`, `provider`, `permission_mode` in the panel header/footer
5. Bind `Ctrl+B` to the toggle in `event/keys.rs`.

**Done when**:

- `Ctrl+B` toggles the panel.
- Below 130 columns the panel is auto-hidden regardless of state.
- Toggling the panel re-wraps the messages area on the same frame
  (no visible cuts or empty columns from stale cache).
- The panel shows the currently running tool the moment a tool starts.
- TestBackend golden snapshots for "panel off" and "panel on" pass.

### PR #3 — Data Model + Tasks/History + Snapshot Tests (~450 LOC)

**Files**:
- `stream.rs` — converter only.
- `tools_display/` (new directory replacing the single file):
  `mod.rs`, `format.rs`, `render_collapsed.rs`, `render_expanded.rs`,
  `helpers.rs`.
- `render/side_panel/` (new directory replacing the single file):
  `mod.rs`, `activity.rs`, `tasks.rs`, `history.rs`.
- `tests/snapshots.rs` (new).

**Tasks**:

1. Add `ActivityItem` and `FileActivity` types to `app.rs` (shapes per
   the [Data Model](#data-model) section). Cap activity at 50 items
   per the visual rules; cap file activity at "current turn + last
   completed turn".
2. Add `ChatMessage::tool_events: Vec<ActivityItem>`. Stop pushing
   `\n● {tool}` and `\n   ⎿ {result}` strings into `current_response`
   (`stream.rs:62, 72, 128`). Push to `tool_events` instead. The
   `[tool-summary]` marker in the assistant message is also moved.
3. Migrate the marker parsers in
   `render_assistant_content_collapsed` (`tools_display.rs:178-205`)
   and `render_assistant_content_expanded` (`tools_display.rs:283-325`)
   to consume `ChatMessage::tool_events` directly. The visual output
   for completed turns must be byte-identical to the pre-PR rendering
   — verified by snapshot tests.
4. Split `tools_display.rs` into a module so each file stays under 130
   LOC. Approximate distribution: `format.rs` 100, `render_collapsed.rs`
   90, `render_expanded.rs` 110, `helpers.rs` 40, `mod.rs` 40 (re-exports).
5. Implement Tasks and History tabs in `render/side_panel/`. Tasks
   shows currently running and recently completed `ActivityItem`s.
   History shows the last few completed turns.
6. Add six renderer snapshot tests using `ratatui::backend::TestBackend`.
   Store expected output as checked-in golden strings or inline expected text.
   Use `similar::TextDiff` only to produce readable assertion diffs
   (`similar = "2"` is already in `Cargo.toml`, so no new dev-dependency):
   - single-tool collapsed render
   - multi-tool group collapsed render
   - error-state rendering
   - `[tool-summary]` line rendering after migration
   - empty-result rendering
   - diff-block rendering

**Done when**:

- `grep -R '\[tool-summary\]\|push_str.*SYM_BULLET' crates/code-cli-tui/src/`
  returns zero hits.
- All six snapshot tests pass.
- Every file under `crates/code-cli-tui/src/` stays at ≤500 LOC.
- `cargo clippy -p code-cli-tui -- -D warnings` is clean.
- Visual diff of an existing transcript before/after PR #3 shows no
  user-visible change to completed turns.

### Out of Scope for the Workspace MVP

The following items from the original plan are deferred until the
3-PR sequence above ships:

- **Transcript search (`Ctrl+F`)**. The original plan placed it in
  Phase 4. It does not depend on the workspace data model and is
  cheaper to do as a standalone PR after the panel stabilizes.
- **Command palette fuzzy matching**. Independent of the panel; do it
  separately when slash-menu friction becomes the top complaint.

## Risks and Constraints

### Do not run shell commands from rendering

The side panel should not call `git`, `cargo`, or filesystem scans during
rendering. It should render state already collected by the event loop.

### Keep render functions pure

Rendering should read from `App` and draw. Mutations should happen in event or
stream handling.

### Avoid unbounded growth

Activity lists must be bounded. A long agent turn can produce many events.

### Avoid chat duplication

The side panel should summarize operational state. The actual assistant answer
belongs in the main transcript.

### Keep narrow terminal behavior safe

The right panel should disappear before it makes the message area unusable.
No layout path should rely on normal subtraction for terminal dimensions; use
`saturating_sub`.

### Cache key must use the actual message pane width

This was missed by the original plan and is the single highest-risk item
in PR #2. `update_msg_cache` (`render/messages.rs:15-21`) currently keys
the cache on `(terminal_width, tools_collapsed)`. Toggling the side panel
does not change `terminal_width`, so the cache is not invalidated; but the
messages area is now ~38 columns narrower, and the cached lines were
wrapped for the old width. The result is visible cuts and trailing empty
gaps. The fix is to key on `messages_area_width`, the actual width of the
message pane after the layout split. `side_panel_visible` is useful state, but
it is not sufficient as a cache key because different panel widths can produce
different message widths while visibility remains unchanged. Since the current
event loop calls `update_msg_cache(app)` before `render::ui` computes layout,
PR #2 must either pass the computed message width into cache update or move
cache update into the render path where the message area is known. This is the
explicit acceptance criterion #2 of PR #2.

### Tool events live in their own data, not the response string

`stream.rs:62, 72, 128` push `\n● {tool}`, `\n   ⎿ {result}`, and
`[tool-summary]` markers into `current_response: String`. The marker
parsers in `tools_display.rs:178-205, 283-325` then re-extract structure
from those markers at render time. Any side-panel data feed that reads
from `current_response` is a parallel parser, not a separation. PR #3
moves tool events to `ChatMessage::tool_events: Vec<ActivityItem>` and
makes the marker parsers consume the new field directly.

### `tools_display.rs` is at the file-length limit

The file is already 380 LOC. Adding the ActivityItem converter without
splitting the module would push it past the 500-line hook block. PR #3
splits it into a directory module before adding new code.

## Future Work

These are useful, but should not block the MVP:

- Real-time token counters during streaming. This requires forwarding provider
  usage events before `TurnComplete`.
- `max effort` or reasoning effort display. This requires storing the model
  reasoning setting in config or turn params.
- Diff preview for selected files. Start with changed-file summaries first.
- Git branch and dirty count. Collect outside render, likely after turns or on
  an interval.
- Open selected file in editor. This requires platform-specific command
  handling and should be explicit.

## Recommended First PR

PR #1 (Toast) ships first because it is the smallest isolated change and
gives the user a visible improvement on the next merge. The original
"side panel state and `Ctrl+B`" first-PR proposal moved to PR #2 — it is
still a small change (~130 LOC) but depends on the cache-key fix to be
visually correct.

See [PR #1 — Toast](#pr-1--toast-80-loc) for the full spec.

## Partial Merge Matrix

This table shows what a user gets after each PR lands, in order. PR #2
and #3 each add value; no PR is a placeholder.

| Capability | After #1 | After #2 | After #3 |
|---|:---:|:---:|:---:|
| Clipboard-copy toast | ✓ | ✓ | ✓ |
| `Ctrl+B` panel toggle | – | ✓ | ✓ |
| Activity "Current" (running tool, this-turn counts, model, perm) | – | ✓ | ✓ |
| Cache key uses message pane width (no visual cuts on toggle) | – | ✓ | ✓ |
| Tasks tab (recently completed activity) | – | – | ✓ |
| History tab (last few turns) | – | – | ✓ |
| `current_response` decoupled from tool markers | – | – | ✓ |
| Snapshot test coverage for collapse/expand | – | – | ✓ |
| `tools_display.rs` ≤ 500 LOC | as-is | as-is | ✓ (split) |

## Architecture Decision Record

**Decision.** Implement the workspace panel as three sequential PRs
(Toast → Side panel + cache fix + minimal Activity → Data-model
decoupling + tabs + tests). Use existing `App` fields for PR #2 and
defer the `current_response` decoupling and module split to PR #3.

**Drivers.**

1. Each PR must be independently mergeable with user-visible value, so
   any single PR can be reverted without leaving a half-built feature.
2. No new snapshot dependency. Use `TestBackend` plus checked-in golden
   strings, and use the existing `similar = "2"` crate only for readable
   assertion diffs.
3. Hook compliance: every file ≤500 LOC, every function ≤40 LOC, no
   `unwrap`/`expect`/`panic` in production paths.
4. The `current_response` coupling is a real architectural debt that
   the workspace work must clean up rather than paper over.

**Alternatives considered.**

- **Original five-phase plan**: Phase 1 (panel shell) was framed as
  "no data-flow changes". This is technically correct — Phase 1 alone
  does not break anything — but it omitted the cache invalidation bug,
  so a Phase 1 merge would ship visibly broken on toggle. Rejected.
- **One mega-PR (panel + data model + tests)**: ~660 LOC. Too large to
  review confidently for a junior developer; revert risk concentrated.
  Rejected.
- **Sub-struct refactor first** (`WorkspaceState`, `StreamState`,
  `InputState` everywhere before any UI work): zero user-visible value
  for a multi-hundred-LOC change touching every call site. Rejected as
  YAGNI.
- **Cache key as `(width, count, hash)` triple**: proposed in an
  earlier iteration; rejected because the cache is append-only
  per-message immutable (`render/messages.rs:24`), so message count
  and content hash are redundant and harmful (each new message would
  invalidate the entire cache).

**Why chosen.** Three PRs is the smallest split that gives every PR
non-trivial standalone value while keeping each one inside reviewable
size. PR #2 carries the cache-key fix because that is where the bug
becomes user-visible. PR #3 carries the data-model and the module
split together because the split is forced by the new converter code.

**Consequences.**

- Zero new dependencies.
- Total ~660 LOC across three PRs, with the largest at 450.
- Six renderer snapshot tests added, establishing TestBackend plus golden
  strings as the renderer test pattern for future work.
- PR #2's cache-key change touches the cache invalidation path, which
  is a hot frame-loop function. Benchmarking is not required but the
  change should be reviewed for any per-frame allocation it might
  introduce.

**Follow-ups.**

- Capture snapshot baselines on the first PR #3 merge.
- Add a unit test for the `messages_area_width` derivation when PR #2
  lands.
- Update keybinding help text to mention `Ctrl+B`.
- Re-evaluate the omitted `Toast::level` enum once Activity success/
  error coloring lands in PR #3 — reintroduce only if needed.
- Transcript search (`Ctrl+F`) and command-palette fuzzy matching from
  the original plan remain useful but are out of scope for this MVP.
