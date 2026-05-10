use crate::*;
use std::sync::Arc;

/// Which consensus workflow spawned the current swarm. `polling.rs` reads
/// this on `SwarmDone` to choose the synthesis prompt — Plan asks for a
/// unified execution plan, Debug asks for a unified hypothesis + fix.
pub(crate) enum ConsensusWorkflow {
    Plan(String),
    Debug(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConsensusKind {
    Plan,
    Debug,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConsensusStage {
    Collecting,
    Synthesizing,
    Done,
    Failed,
}

pub(crate) struct ConsensusStatus {
    pub(crate) kind: ConsensusKind,
    pub(crate) stage: ConsensusStage,
    pub(crate) subject: String,
    pub(crate) completed_agents: usize,
    pub(crate) failed_agents: usize,
    pub(crate) total_agents: usize,
    pub(crate) expires_at: Option<std::time::Instant>,
}

pub(crate) struct SwarmAgentStatus {
    pub(crate) agent_id: String,
    pub(crate) task_id: String,
    pub(crate) task_label: String,
    pub(crate) status: code_cli_core::swarm::SwarmProgressStatus,
    pub(crate) preview: Option<String>,
}

pub(crate) struct SwarmStatus {
    pub(crate) total_tasks: usize,
    pub(crate) completed_tasks: usize,
    pub(crate) failed_tasks: usize,
    pub(crate) agents: Vec<SwarmAgentStatus>,
    pub(crate) expires_at: Option<std::time::Instant>,
}

/// State for an active `/ralph` loop.
///
/// Ralph is an autonomous "keep going until done" product feature. The TUI
/// auto-submits follow-up turns until the assistant emits a standalone `DONE`
/// sentinel, the user stops it, or the configured safety iteration cap is hit.
pub(crate) struct RalphLoopState {
    pub(crate) task: String,
    pub(crate) iteration: u32,
    pub(crate) max_iterations: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlanPipelineStage {
    Designing,
    Developing,
}

pub(crate) struct PlanPipelineRuntime {
    pub(crate) original_prompt: String,
    pub(crate) stage: PlanPipelineStage,
    pub(crate) restore_provider: Arc<dyn code_cli_provider::LlmProvider>,
    pub(crate) restore_model: String,
    pub(crate) restore_provider_name: String,
    pub(crate) restore_provider_mode: String,
    pub(crate) restore_permission_mode: code_cli_tools::PermissionMode,
    pub(crate) development_permission_mode: code_cli_tools::PermissionMode,
}

// ── Interactive Picker ─────────────────────────────────────

/// An interactive selection list (arrow keys + Enter)
pub(crate) struct Picker {
    pub(crate) title: String,
    pub(crate) items: Vec<PickerItem>,
    pub(crate) selected: usize,
    pub(crate) scroll: usize,
    pub(crate) filter: String,
    pub(crate) action: PickerAction,
}

#[derive(Clone, Default)]
pub(crate) struct PickerItem {
    pub(crate) label: String,
    pub(crate) value: String,
    pub(crate) hint: String,
    /// Visual category divider — rendered dimmed, not selectable, skipped by
    /// arrow-key navigation. `value` and `hint` are ignored for separators.
    #[allow(dead_code)]
    pub(crate) is_separator: bool,
}

/// What happens when the user picks an item
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) enum PickerAction {
    RunCommand,
    InsertMention,
    ChangeModel,
    ChangeProvider,
    PlanPipelineMenu,
    PlanPipelineDesignProvider,
    PlanPipelineDesignModel,
    PlanPipelineDevelopmentProvider,
    PlanPipelineDevelopmentModel,
    ChangeApproval,
    ChangeLanguage,
    ChangePet,
    ResumeSession,
    /// `/pen-edit` opened with no variant signal (no `/`-syntax,
    /// no dictionary keyword, no project extra) — Round 11 stopped
    /// silently defaulting to `list` and instead asks the user.
    /// Selection value is the canonical variant slug (`list`, etc.);
    /// the handler re-invokes `cmd_pen_edit{,_no_open}` with the
    /// original idea text + chosen variant in explicit `/`-syntax.
    PenEditVariant,
    /// `/pen-edit` invoked on a (domain, variant) whose target
    /// `{slug}-{variant}.jsx` already exists. Round 14 surfaces this
    /// before the prep pipeline kicks off so prior work isn't
    /// silently overwritten. Selection values are the sentinels
    /// `__overwrite__` (rotate to .bak.jsx, then proceed),
    /// `__new__` (find next free `-N` suffix and proceed under that),
    /// or `__cancel__` (abort).
    PenEditConflict,
}

/// Result from a background async task (Compact, Swarm)
pub(crate) enum BackgroundResult {
    Compacted(anyhow::Result<(usize, usize)>),
    CompactionSkipped,
    ProgressMessage(String),
    SwarmProgress(code_cli_core::swarm::SwarmProgressEvent),
    SwarmDone {
        summary: String,
        log: String,
        results: String,
        completed_count: usize,
        failed_count: usize,
    },
    SwarmFailed(String),
    McpDone {
        config: Option<Box<code_cli_core::AppConfig>>,
        message: String,
    },
    McpFailed(String),
}

// ── Permission Prompt ──────────────────────────────────────

pub(crate) struct PendingPermission {
    pub(crate) tool_name: String,
    #[allow(dead_code)]
    pub(crate) description: String,
    pub(crate) input_summary: String,
    pub(crate) payload: code_cli_tools::PermissionPayload,
    pub(crate) response_tx: tokio::sync::oneshot::Sender<code_cli_tools::PermissionAnswer>,
    pub(crate) selected: usize, // 0=Yes, 1=Always, 2=No
}

// AskUser Prompt

#[allow(dead_code)]
pub(crate) struct PendingAskUser {
    pub(crate) question: String,
    pub(crate) options: Vec<String>,
    pub(crate) response_tx: tokio::sync::oneshot::Sender<String>,
}

// Interview Prompt

pub(crate) struct InterviewPrompt {
    pub(crate) spec_path: String,
    pub(crate) project_kind: String,
    pub(crate) header: Option<String>,
    pub(crate) question: Option<String>,
}

// ── Text Selection (drag to select) ───────────────────────

#[derive(Clone, Copy)]
pub(crate) struct TextSelection {
    pub(crate) start_row: u16,
    pub(crate) start_col: u16,
    pub(crate) end_row: u16,
    pub(crate) end_col: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MessageToolTarget {
    pub(crate) row_start: u16,
    pub(crate) row_end: u16,
    pub(crate) tool_use_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MessageChangeTarget {
    pub(crate) row_start: u16,
    pub(crate) row_end: u16,
    pub(crate) path: String,
    pub(crate) op: String,
}

impl TextSelection {
    pub(crate) fn min_row(&self) -> u16 {
        self.start_row.min(self.end_row)
    }
    pub(crate) fn max_row(&self) -> u16 {
        self.start_row.max(self.end_row)
    }

    /// Columns at the top and bottom anchor of the selection, irrespective
    /// of drag direction. Top is at `min_row`, bottom is at `max_row`.
    pub(crate) fn anchor_cols(&self) -> (u16, u16) {
        if self.start_row <= self.end_row {
            (self.start_col, self.end_col)
        } else {
            (self.end_col, self.start_col)
        }
    }

    /// True if any character is selected (multi-row, or non-empty single row).
    pub(crate) fn has_extent(&self) -> bool {
        self.start_row != self.end_row || self.start_col != self.end_col
    }
}

// ── History Search ─────────────────────────────────────────

pub(crate) struct HistorySearch {
    pub(crate) query: String,
    pub(crate) match_index: usize, // which match we're on (0 = most recent)
    pub(crate) matched_text: String, // the currently matched history entry
}

pub(crate) struct ConversationSearch {
    pub(crate) query: String,
    pub(crate) matches: Vec<ConversationMatch>,
    pub(crate) selected: usize,
}

pub(crate) struct ConversationMatch {
    pub(crate) message_index: usize,
    pub(crate) line_index: usize,
    pub(crate) preview: String,
}

pub(crate) struct ToolOutputRecord {
    pub(crate) name: String,
    pub(crate) summary: String,
    pub(crate) content: String,
    pub(crate) char_count: usize,
    pub(crate) line_count: usize,
    pub(crate) is_error: bool,
    /// Mirrors `ActivityItem::tool_use_id`. Pairs each rendered tool-output
    /// record with the activity row it came from so the side-panel Activity
    /// tab click handler can look up the exact record by id (deterministic
    /// match on the upstream tool-call id, not heuristic name matching).
    pub(crate) tool_use_id: Option<String>,
}

pub(crate) struct ToolOutputViewer {
    pub(crate) selected: usize,
    pub(crate) scroll: u16,
    pub(crate) search: String,
    pub(crate) error_only: bool,
}

/// Snapshot of one file change materialised for the `/changes` overlay.
/// Native tool edits come from the journal; external CLI edits are rebuilt
/// from the current workspace so the overlay can render a unified diff.
pub(crate) struct ChangeRecord {
    pub(crate) ts: u64,
    pub(crate) op: String,
    pub(crate) path: String,
    pub(crate) before: Option<String>,
    pub(crate) after: String,
    pub(crate) added: usize,
    pub(crate) removed: usize,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ChangesViewerMode {
    List,
    Detail,
}

pub(crate) struct ChangesViewer {
    pub(crate) records: Vec<ChangeRecord>,
    pub(crate) selected: usize,
    pub(crate) scroll: u16,
    pub(crate) mode: ChangesViewerMode,
}

/// State for the `/view <path>` overlay. The file's lines are loaded once at
/// open time and held in memory; large files are truncated up-front to keep
/// the render path predictable.
pub(crate) struct FileViewer {
    pub(crate) display_path: String,
    pub(crate) lines: Vec<String>,
    /// `true` when the file was longer than the cap and got truncated.
    pub(crate) truncated: bool,
    pub(crate) scroll: u16,
    pub(crate) search: String,
    /// True while the user is actively editing the search query (`/` mode).
    pub(crate) search_active: bool,
}

pub(crate) struct ActiveToolState {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) started_at: std::time::Instant,
}

pub(crate) struct TurnNotice {
    pub(crate) status: ActivityStatus,
    pub(crate) title: String,
    /// Long-form detail (e.g. "Waiting for the model to choose the next
    /// step"). Wide status bars show it after the short title; narrow bars
    /// keep only the compact title and elapsed time.
    pub(crate) detail: String,
    pub(crate) expires_at: Option<std::time::Instant>,
}

/// One pasted-text chunk that the input buffer references via a placeholder
/// like `[Pasted Content 333 chars]`. Keeping the body out of `app.input`
/// stops large pastes from drowning the input box and makes the surrounding
/// prompt easy to edit. Chunks are expanded back to their original text at
/// submit time and discarded together with the input on clear.
pub(crate) struct PastedChunk {
    pub(crate) placeholder: String,
    pub(crate) text: String,
}

/// Per-message rendered-line cache used by `render::messages`. Pre-rendering
/// markdown + syntect once per message and reusing the styled lines across
/// frames is the difference between O(1) and O(N) render cost as conversation
/// history grows. Parallel vectors map each cached row back to a tool id (for
/// click targeting) and a file-change descriptor (for change-card hit zones).
pub(crate) struct RenderCache {
    /// Cached `Line`s keyed by `App.messages` index.
    pub(crate) lines: Vec<Vec<ratatui::text::Line<'static>>>,
    /// Per-cached-line tool-id back-pointer for click targeting.
    pub(crate) tool_ids: Vec<Vec<Option<String>>>,
    /// Per-cached-line file-change descriptor for change-card hit zones.
    pub(crate) change_targets: Vec<Vec<Option<MessageChangeTarget>>>,
    /// Per-cached-line wrapped height at `width`. Always invalidated alongside
    /// `lines` (width change, drain, clear). Avoids recomputing
    /// `Paragraph::line_count` for every message every frame.
    pub(crate) line_heights: Vec<Vec<u32>>,
    /// `App.tools_collapsed` snapshot at cache-build time. Mismatch invalidates.
    pub(crate) collapsed: bool,
    /// Pane width at cache-build time. Mismatch invalidates.
    pub(crate) width: u16,
}

impl RenderCache {
    pub(crate) fn new() -> Self {
        Self {
            lines: Vec::new(),
            tool_ids: Vec::new(),
            change_targets: Vec::new(),
            line_heights: Vec::new(),
            collapsed: true,
            width: 120,
        }
    }
}

/// Live-turn streaming buffer + incremental render state. Holds the raw
/// assistant text being streamed (`response`), the byte length of the stable
/// prefix already committed to `stable_lines`, and the cached per-line
/// wrapped heights so each frame's incremental render is O(suffix) instead
/// of O(full response). `render_state` carries the markdown renderer's
/// in-flight context (open code fence, list depth, etc.) so a flush
/// mid-fence resumes correctly when the next suffix is rendered.
pub(crate) struct StreamingCache {
    /// Running text of the current assistant turn.
    pub(crate) response: String,
    /// Byte length of the stable prefix already committed to `stable_lines`.
    pub(crate) stable_len: usize,
    /// Pre-rendered styled lines for the stable prefix.
    pub(crate) stable_lines: Vec<ratatui::text::Line<'static>>,
    /// Per-line wrapped height for `stable_lines`, cached at
    /// `stable_heights_width`. Synced lazily in
    /// `ensure_streaming_stable_heights` before each render.
    pub(crate) stable_line_heights: Vec<u32>,
    /// Pane width when `stable_line_heights` was computed. Mismatch
    /// invalidates the height cache.
    pub(crate) stable_heights_width: u16,
    /// Persistent state of the streaming markdown renderer at the end of
    /// the stable prefix — carries `in_code_block`, etc.
    pub(crate) render_state: crate::StreamRenderState,
}

impl StreamingCache {
    pub(crate) fn new() -> Self {
        Self {
            response: String::new(),
            stable_len: 0,
            stable_lines: Vec::new(),
            stable_line_heights: Vec::new(),
            stable_heights_width: 0,
            render_state: crate::StreamRenderState::default(),
        }
    }
}

/// Channel handles + cancel flags for in-flight background tasks driven by
/// the TUI: the general-purpose `Compact`/`Swarm`/`MCP`/`verify` lane (single
/// active task at a time, label rendered on the status bar), `/pen-edit`'s
/// warmup + prep pipeline, the cron scheduler, and the model-discovery
/// fetch. Each lane is drained independently so a transient task ending in
/// one lane never clears unrelated state in another.
pub(crate) struct BgTasks {
    /// General-purpose background channel: Compact / Swarm / MCP / verify
    /// results land here. Single active task at a time.
    pub(crate) general_rx: Option<tokio::sync::mpsc::UnboundedReceiver<BackgroundResult>>,
    /// Cancel flag for the in-flight general-purpose task.
    pub(crate) general_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Status label displayed while the general-purpose task runs.
    pub(crate) general_label: String,
    /// One-shot status channel for `/pen-edit` warmup + browser-open. Drained
    /// independently of `general_rx` so a transient pen-edit task ending
    /// does NOT clear unrelated permission state via `finish_background`.
    pub(crate) pen_event_rx: Option<tokio::sync::mpsc::UnboundedReceiver<String>>,
    /// Final outcome from `/pen-edit`'s prep pipeline (warmup → wait for
    /// dashboard → write stub → bind). When `Ready`, `poll_pen_prep` turns
    /// it into a hidden-submit prompt; on `Failed`, the message goes
    /// straight to system chat.
    pub(crate) pen_prep_rx:
        Option<tokio::sync::mpsc::UnboundedReceiver<crate::commands::PenPrepOutcome>>,
    /// Cancels the in-flight `/pen-edit` prep pipeline. Re-invoking
    /// `/pen-edit` while a prep is in flight cancels the prior task instead
    /// of silently dropping its status channel.
    pub(crate) pen_prep_cancel: Option<tokio_util::sync::CancellationToken>,
    /// Cron tick result channel.
    pub(crate) cron_rx:
        Option<tokio::sync::mpsc::UnboundedReceiver<code_cli_core::cron::CronResult>>,
    /// Model-discovery fetch results consumed by the `/model` picker.
    pub(crate) model_fetch_rx: Option<
        tokio::sync::mpsc::UnboundedReceiver<crate::commands::model_discovery::ModelFetchOutcome>,
    >,
    /// Model-discovery sender end retained on `App` so each spawned fetch
    /// task can clone it.
    pub(crate) model_fetch_tx: Option<
        tokio::sync::mpsc::UnboundedSender<crate::commands::model_discovery::ModelFetchOutcome>,
    >,
}

impl BgTasks {
    pub(crate) fn new() -> Self {
        Self {
            general_rx: None,
            general_cancel: None,
            general_label: String::new(),
            pen_event_rx: None,
            pen_prep_rx: None,
            pen_prep_cancel: None,
            cron_rx: None,
            model_fetch_rx: None,
            model_fetch_tx: None,
        }
    }
}

/// Visual modal overlays. Each `Option<X>` is `Some` while the overlay is
/// open; `None` otherwise. The `*_visible` flags carry pure presence state
/// for overlays whose body isn't a separate struct (keyboard help, `/skills`
/// popup). `skills_help_scroll` lives here too because it's part of that
/// overlay's view state.
pub(crate) struct Overlays {
    /// Interactive selection list (`/model`, `/provider`, mention picker, etc).
    pub(crate) picker: Option<Picker>,
    /// MCP manager overlay and custom-command wizard.
    pub(crate) mcp_ui: Option<crate::mcp_ui::McpUi>,
    /// Full-content tool output viewer (Ctrl+T).
    pub(crate) tool_output_viewer: Option<ToolOutputViewer>,
    /// `/changes` overlay with materialised file change records.
    pub(crate) changes_viewer: Option<ChangesViewer>,
    /// `/view <path>` overlay for read-only file inspection.
    pub(crate) file_viewer: Option<FileViewer>,
    /// Current-mode keyboard shortcut overlay flag.
    pub(crate) help_visible: bool,
    /// `/skills` popup overlay flag.
    pub(crate) skills_help_visible: bool,
    /// Scroll position inside the `/skills` overlay. Independent of
    /// `help_visible` so opening one doesn't reset the other.
    pub(crate) skills_help_scroll: u16,
}

impl Overlays {
    pub(crate) fn new() -> Self {
        Self {
            picker: None,
            mcp_ui: None,
            tool_output_viewer: None,
            changes_viewer: None,
            file_viewer: None,
            help_visible: false,
            skills_help_visible: false,
            skills_help_scroll: 0,
        }
    }
}

// ── App State ──────────────────────────────────────────────

pub(crate) struct App {
    pub(crate) input: String,
    /// Cursor position in input (char index, not byte)
    pub(crate) cursor: usize,
    /// Selection anchor in the input buffer. When present and different from
    /// `cursor`, the selected range is `min(anchor, cursor)..max(anchor, cursor)`.
    pub(crate) input_selection_anchor: Option<usize>,
    /// Long pastes that have been replaced by a `[Pasted Content N chars]`
    /// placeholder in `input`. Submit-time expansion looks up each
    /// placeholder by id and substitutes the real text.
    pub(crate) pasted_chunks: Vec<PastedChunk>,
    /// Monotonic counter for `pasted_chunks` ids; resets together with
    /// `input` on `input_clear()`.
    pub(crate) next_paste_id: usize,
    /// Suppress `Enter`-as-submit until this instant. Set whenever a paste
    /// containing newlines lands in the buffer (or when a rapid-insert burst
    /// is in flight) so leftover newlines from a fragmented Windows-conhost
    /// paste cannot accidentally queue/submit the message. The boolean
    /// version of this flag only blocked one Enter, which lost mid-paste
    /// content when the OS delivered multiple newlines as separate events.
    pub(crate) paste_submit_guard_until: Option<std::time::Instant>,
    /// Wall-clock time of the most recent `input_insert` call. Combined with
    /// `rapid_insert_chars` it lets us detect paste bursts that the
    /// synthetic-burst detector failed to bundle — when Windows delivers
    /// pasted chars with gaps that exceed `SOLO_WINDOW`, every char falls
    /// through to the solo-key path and `input_insert(c)` runs once per char.
    pub(crate) last_input_insert_at: Option<std::time::Instant>,
    /// Count of consecutive `input_insert` calls each within
    /// `RAPID_INSERT_WINDOW` of the previous one. Reset whenever a gap longer
    /// than the window is observed (real typing) or when compaction fires.
    pub(crate) rapid_insert_chars: usize,
    pub(crate) messages: Vec<ChatMessage>,
    pub(crate) scroll: u32,
    /// Last mouse Y position for drag-to-scroll
    pub(crate) drag_last_y: Option<u16>,
    pub(crate) engine: code_cli_core::Engine,
    pub(crate) mcp_runtime: Arc<code_cli_tools::mcp_runtime::McpRuntime>,
    pub(crate) config: code_cli_core::AppConfig,
    pub(crate) provider_name: String,
    pub(crate) provider_mode: String,
    pub(crate) cwd: String,
    pub(crate) is_streaming: bool,
    pub(crate) streaming_cache: StreamingCache,
    // Token tracking
    pub(crate) last_input_tokens: u32,
    pub(crate) last_output_tokens: u32,
    pub(crate) stream_usage: Option<code_cli_provider::TokenUsage>,
    pub(crate) total_input_tokens: u64,
    pub(crate) total_output_tokens: u64,
    pub(crate) usage_windows: UsageWindowTotals,
    /// Per-minute rate-limit buckets sourced from streaming response headers
    /// or CLI tooling. Distinct from `oauth_poll_rx` which carries account-wide
    /// `5h`/`wk`/`sn`/`op` quotas.
    pub(crate) stream_rate_limits: Option<code_cli_provider::RateLimitSnapshot>,
    /// Latest snapshot from the OAuth quota polling task (Anthropic only).
    pub(crate) oauth_poll_rx:
        Option<tokio::sync::watch::Receiver<code_cli_provider::oauth_usage::PollSnapshot>>,
    /// Cancel handle for the OAuth quota polling task.
    pub(crate) oauth_poll_cancel: Option<tokio_util::sync::CancellationToken>,
    /// Last time we observed an `Active` `PollSnapshot`. Used by `render::status`
    /// for stale-fallback merge decisions.
    pub(crate) polled_rate_limits_at: Option<std::time::Instant>,
    // Animation frame counter
    pub(crate) frame: u32,
    // Prompt pet (animated mascot on the input box top border).
    // `None` disables the pet entirely.
    pub(crate) current_pet: Option<crate::render::pet::PetKind>,
    // Last rendered pet area on screen. Written by the input renderer
    // (interior mutability — render takes `&App`) and read by the mouse
    // handler to detect clicks on the pet.
    pub(crate) pet_click_area: std::cell::Cell<Option<ratatui::layout::Rect>>,
    // When `Some(t)` and `t > now`, the pet shows a happy "petted" reaction
    // — drives a temporary mood/color override after a click.
    pub(crate) pet_loved_until: Option<std::time::Instant>,
    // Side-panel scrollbar hit area. `Some((body_area, max_scroll))` while the
    // panel renders a scrollbar; `None` otherwise. Written by the side-panel
    // renderer (interior mutability — render takes `&App`) and read by the
    // mouse handler so clicks/drags on the thumb map to a scroll position.
    pub(crate) side_panel_scrollbar: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub(crate) side_panel_scrollbar_max: std::cell::Cell<u16>,
    // True between mouse-down and mouse-up while the user is dragging the
    // side-panel scrollbar thumb. Lets drag continue even when the cursor
    // briefly leaves the scrollbar column.
    pub(crate) side_panel_scroll_drag: bool,
    // Messages-area scrollbar hit area + max scroll. Same pattern as the
    // side-panel scrollbar above, but for the chat history scrollbar drawn
    // by `render::messages::render_scrollbar`. The mouse handler uses these
    // to map a click row → `app.scroll` so the scrollbar is draggable.
    pub(crate) messages_scrollbar_track: std::cell::Cell<Option<ratatui::layout::Rect>>,
    pub(crate) messages_scrollbar_max: std::cell::Cell<u32>,
    pub(crate) messages_scroll_drag: bool,
    /// Visible chat rows that correspond to a tool output record. Published
    /// by the message renderer each frame and consumed by mouse handling so
    /// clicking a rendered tool line opens the exact `Ctrl+T` detail.
    pub(crate) message_tool_targets: std::cell::RefCell<Vec<MessageToolTarget>>,
    pub(crate) message_change_targets: std::cell::RefCell<Vec<MessageChangeTarget>>,
    /// Line index inside the Activity tab's `body_lines` where the
    /// execution timeline's first item starts. The timeline renders items
    /// newest-first, so a click at line `timeline_start + k` corresponds
    /// to `activity_items[len - 1 - k]`. Publishing this single offset
    /// avoids storing one entry per row in a `RefCell<Vec>` that the mouse
    /// handler would have to scan.
    pub(crate) activity_timeline_start: std::cell::Cell<Option<usize>>,
    /// Number of raw timeline rows rendered after `activity_timeline_start`.
    /// Older grouped summary rows are intentionally not clickable.
    pub(crate) activity_timeline_len: std::cell::Cell<usize>,
    /// Line index inside Activity body lines for the sub-agent retry hint.
    /// Mouse handling maps this back through the side-panel scroll offset.
    pub(crate) activity_retry_line: std::cell::Cell<Option<usize>>,
    /// Cached `body_area` rect for the Activity tab. Used by the mouse
    /// handler together with `activity_timeline_start` and the panel
    /// scroll offset to translate a click row → activity-item index.
    pub(crate) activity_body_area: std::cell::Cell<Option<ratatui::layout::Rect>>,
    // Slash command menu
    pub(crate) menu_visible: bool,
    pub(crate) menu_selected: usize,
    pub(crate) menu_scroll: usize,
    pub(crate) menu_items: Vec<SlashCommandItem>,
    // Input history
    pub(crate) input_history: Vec<String>,
    pub(crate) history_index: Option<usize>,
    pub(crate) saved_input: String,
    // Auto-scroll
    pub(crate) auto_scroll: bool,
    // Deferred async actions from sync slash command handler
    pub(crate) pending_action: Option<PendingAction>,
    // Background task channels (general-purpose, /pen-edit, cron, model fetch)
    pub(crate) bg_tasks: BgTasks,
    /// Stored `/pen-edit` invocation waiting for the user to pick a
    /// variant via the picker overlay. `(original_idea, is_no_open)`.
    /// Set when `cmd_pen_edit{,_no_open}` opens the variant picker
    /// because `parse_idea` returned `variant=None`; cleared by the
    /// picker dispatcher when the user picks (handler re-invokes
    /// `cmd_pen_edit{,_no_open}` with `{idea}/{value}` syntax) or by
    /// `Esc` (cancel).
    pub(crate) pen_edit_pending_arg: Option<(String, bool)>,
    /// Stored `/pen-edit` invocation waiting for the user to resolve
    /// a target-file conflict. `(idea, variant, is_no_open)`. Set
    /// when `cmd_pen_edit{,_no_open}` would otherwise overwrite an
    /// existing `{slug}-{variant}.jsx`; the conflict picker offers
    /// overwrite-with-backup, new-with-suffix, or cancel.
    pub(crate) pen_edit_pending_conflict: Option<(String, String, bool)>,
    // Modal overlays (picker, mcp_ui, viewers, help)
    pub(crate) overlays: Overlays,
    // Command palette convenience state
    pub(crate) command_recents: Vec<String>,
    pub(crate) command_favorites: Vec<String>,
    // Right-side developer workspace panel
    pub(crate) workspace: WorkspaceState,
    // Loaded skill registry (~/.code-cli/skills/ + ./.code-cli/skills/)
    pub(crate) skill_registry: code_cli_core::skills::SkillRegistry,
    // Names of skills currently injected into the system prompt
    pub(crate) active_skills: std::collections::HashSet<String>,
    // Transient non-chat notification
    pub(crate) toast: Option<Toast>,
    // Vim mode state (only active when config.tui.vim_mode is true)
    pub(crate) vim_normal: bool, // true = normal mode, false = insert mode
    // Cron scheduler (lazily initialized on first /cron or /loop use)
    pub(crate) cron: Option<Arc<code_cli_core::cron::CronScheduler>>,
    // Session tracking
    pub(crate) session_start: std::time::Instant,
    pub(crate) estimated_cost: f64,
    // Active tool/agent tracking
    pub(crate) active_tool: Option<String>,
    pub(crate) tool_start_time: Option<std::time::Instant>,
    pub(crate) active_tools: Vec<ActiveToolState>,
    // Thinking state
    pub(crate) current_thinking: String,
    // New messages received while scrolled up (for "jump to bottom" pill)
    pub(crate) unseen_messages: u32,
    // Ctrl+C double-tap tracking (first press cancels, second exits)
    pub(crate) last_ctrl_c: Option<std::time::Instant>,
    // Tool display: collapsed by default (Ctrl+O to toggle)
    pub(crate) tools_collapsed: bool,
    // Render cache: cached rendered lines per message index + collapsed state + width
    pub(crate) render_cache: RenderCache,
    // Permission prompt from tool execution
    pub(crate) perm_rx:
        Option<tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::PermissionPrompt>>,
    pub(crate) pending_permission: Option<PendingPermission>,
    pub(crate) ask_user_rx:
        Option<tokio::sync::mpsc::UnboundedReceiver<code_cli_tools::AskUserPrompt>>,
    pub(crate) pending_ask_user: Option<PendingAskUser>,
    pub(crate) interview_prompt: Option<InterviewPrompt>,
    // Inline custom API base URL capture flow (next chat input is the endpoint URL).
    pub(crate) pending_base_url: Option<crate::commands::auth_setup::PendingBaseUrl>,
    // Inline API key capture flow (next chat input is the key for this provider).
    pub(crate) pending_api_key: Option<crate::commands::auth_setup::PendingApiKey>,
    // Cached `/models` listings keyed by provider name. Populated by
    // `model_discovery::poll_model_fetch_results`; consumed by `/model` picker.
    pub(crate) model_list_cache: std::collections::HashMap<String, Vec<String>>,
    // Ctrl+R reverse history search
    pub(crate) history_search: Option<HistorySearch>,
    // Ctrl+F conversation search
    pub(crate) conversation_search: Option<ConversationSearch>,
    // Terminal width (updated each frame for dynamic layout)
    pub(crate) terminal_width: u16,
    /// When `Some(_)`, a consensus workflow (`/plan` or `/debug`) is in
    /// flight: sub-agents are drafting plans concurrently via swarm. On
    /// `BackgroundResult::SwarmDone` the polling loop reads this, fires a
    /// synthesis-and-execute submit specific to the kind, and clears the
    /// field. Cleared on Ctrl+C / disconnect / SwarmFailed.
    pub(crate) consensus_workflow: Option<ConsensusWorkflow>,
    /// Set true by `/plan --review <task>` so the post-consensus synthesis
    /// is paused at the approval gate instead of auto-submitting. Reset to
    /// false right after `polling.rs` has read it.
    pub(crate) consensus_review_mode: bool,
    /// Synthesis prompt that has been built but is waiting for user
    /// approval (`/run`) or cancellation (`/cancel-plan`). Only populated
    /// when a `/plan --review` consensus completes.
    pub(crate) pending_consensus_synthesis: Option<String>,
    /// Original `/plan --review <task>` task string, kept alongside the
    /// pending synthesis so `/replan <feedback>` can combine the two and
    /// restart the consensus without forcing the user to retype the task.
    pub(crate) pending_consensus_task: Option<String>,
    /// User-facing progress state for the Activity tab. This intentionally
    /// outlives `consensus_workflow` because stage 2 is a normal model turn,
    /// not a background swarm.
    pub(crate) consensus_status: Option<ConsensusStatus>,
    /// Generic `/swarm` and `/subagent` progress for the Activity tab.
    /// Consensus workflows have their own `consensus_status` card.
    pub(crate) swarm_status: Option<SwarmStatus>,
    /// Active Ralph self-referential loop, if any. See `RalphLoopState`.
    pub(crate) ralph_loop: Option<RalphLoopState>,
    /// Active two-stage Plan Pipeline turn, if any.
    pub(crate) plan_pipeline: Option<PlanPipelineRuntime>,
    /// Latest assistant-presented A/B or numbered choice set. Used to expand
    /// short follow-up replies like `B` before sending them to any provider.
    pub(crate) pending_decision: Option<crate::decision::PendingDecision>,
    // Queued message: submitted during streaming, auto-sent after turn completes
    pub(crate) queued_message: Option<String>,
    // Text selection (drag to select → auto-copy to clipboard)
    pub(crate) selection: Option<TextSelection>,
    pub(crate) last_frame_buffer: Option<ratatui::buffer::Buffer>,
    // Theme (true = dark, false = light)
    pub(crate) dark_theme: bool,
    // Turn timing (for "Responded in Xs" display)
    pub(crate) turn_start: Option<std::time::Instant>,
    // Tool call tracking for turn summary (e.g., "Read 3 files, ran 2 bash commands")
    pub(crate) turn_tool_counts: Vec<(String, u32)>,
    // Tool call tracking across the entire session — never cleared between
    // turns. Powers the GraphQuery vs Grep A/B telemetry surfaced in the
    // side panel's session-metrics block.
    pub(crate) session_tool_counts: Vec<(String, u32)>,
    // Number of turns where Grep was used before GraphQuery — counted at
    // the moment GraphQuery is first called in a turn that already saw a
    // Grep. A non-zero value means the model is reaching for Grep first
    // and only falling back to GraphQuery, which is the anti-pattern the
    // GraphQuery prompt steering is trying to eliminate.
    pub(crate) grep_before_graph_in_turn: u32,
    // Set true after the first successful Edit/Write/AstEdit in this CLI
    // process, so the one-time `/undo` discovery hint fires only once.
    pub(crate) undo_hint_shown: bool,
    // Number of edits currently sitting in the workspace edit journal —
    // i.e. how many `/undo` steps are available right now. Cached so the
    // status bar does not have to re-read the journal on every render.
    // Refreshed on edit completion, on /undo and /undo-turn, and on
    // session resume / startup.
    pub(crate) undo_pending_count: u32,
    // Tool inputs waiting for their result. The engine can announce several
    // tool calls before results arrive, so result rendering must not rely on a
    // single active tool slot.
    pub(crate) pending_tool_inputs: Vec<(String, String, serde_json::Value)>,
    // Center-bottom workflow notice shown during and just after a turn.
    pub(crate) turn_notice: Option<TurnNotice>,
    // Deferred queued message submit (frame delay to allow render between turns)
    pub(crate) queued_submit_frame: u32,
    // Full tool outputs available through the tool output viewer (Ctrl+T)
    pub(crate) tool_outputs: Vec<ToolOutputRecord>,
}

#[derive(Clone)]
pub(crate) struct ChatMessage {
    pub(crate) role: String,
    pub(crate) content: String,
}

// Submodules contain the bulk of `impl App`. Submodules access App's private
// fields because Rust grants child modules visibility into their parent
// module's private items.
//
// - `input`: text-buffer cursor edits.
// - `skills_sync`: skill registry reload + engine system-prompt sync.
// - `commands`: slash command recents/favorites.
// - `messages`: chat history + tool output buffer mutators (with cap trim).
// - `turn`: turn notice + active-tool tracking + workspace reset.
// - `history`: input history search + cap trim.
mod commands;
mod history;
// `pub(crate)` so the paste-placeholder helpers (`expand_paste_placeholders`,
// `paste_warrants_placeholder`, `format_paste_placeholder`) are reachable
// from the event/key handlers — they live next to `input_clear` because the
// chunk lifetime is bound to the input buffer.
pub(crate) mod input;
mod messages;
mod skills_sync;
mod turn;

impl App {
    pub(crate) fn lang(&self) -> &str {
        &self.config.tui.language
    }

    /// Jump to bottom: enable auto-scroll and clear unseen counter.
    pub(crate) fn jump_to_bottom(&mut self) {
        self.scroll = 0;
        self.auto_scroll = true;
        self.unseen_messages = 0;
    }
}

// ── Free helpers ────────────────────────────────────────────

pub(crate) fn tool_output_record(
    name: String,
    summary: String,
    content: String,
    is_error: bool,
    tool_use_id: Option<String>,
) -> ToolOutputRecord {
    let char_count = content.chars().count();
    let line_count = content.lines().count();
    ToolOutputRecord {
        name,
        summary,
        content,
        char_count,
        line_count,
        is_error,
        tool_use_id,
    }
}

pub(super) fn active_tool_fields(
    active_tools: &[ActiveToolState],
) -> (Option<String>, Option<std::time::Instant>) {
    active_tools
        .last()
        .map(|tool| (Some(tool.name.clone()), Some(tool.started_at)))
        .unwrap_or((None, None))
}

pub(super) fn upsert_active_tool(
    active_tools: &mut Vec<ActiveToolState>,
    id: &str,
    name: &str,
    started_at: std::time::Instant,
) {
    if let Some(tool) = active_tools.iter_mut().find(|tool| tool.id == id) {
        tool.name = name.to_string();
        tool.started_at = started_at;
    } else {
        active_tools.push(ActiveToolState {
            id: id.to_string(),
            name: name.to_string(),
            started_at,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_output_record_precomputes_counts() {
        let output = tool_output_record(
            "Bash".to_string(),
            "done".to_string(),
            "alpha\nbeta".to_string(),
            false,
            None,
        );

        assert_eq!(output.char_count, 10);
        assert_eq!(output.line_count, 2);
    }

    /// Pin the round-trip of the new bridge id: an output record built from
    /// a tool result keeps the call id so the side-panel Activity tab can
    /// match an activity row to its rendered record without scanning by
    /// name (which would clash for repeated identical tools).
    #[test]
    fn tool_output_record_carries_tool_use_id_when_provided() {
        let output = tool_output_record(
            "Bash".to_string(),
            "done".to_string(),
            "alpha".to_string(),
            false,
            Some("toolu_42".to_string()),
        );

        assert_eq!(output.tool_use_id.as_deref(), Some("toolu_42"));
    }

    #[test]
    fn active_tool_fields_follow_latest_running_tool() {
        let first = std::time::Instant::now();
        let second = first + std::time::Duration::from_secs(1);
        let tools = vec![
            ActiveToolState {
                id: "tool-1".to_string(),
                name: "Read".to_string(),
                started_at: first,
            },
            ActiveToolState {
                id: "tool-2".to_string(),
                name: "Bash".to_string(),
                started_at: second,
            },
        ];

        let (name, started_at) = active_tool_fields(&tools);

        assert_eq!(name.as_deref(), Some("Bash"));
        assert_eq!(started_at, Some(second));
    }

    #[test]
    fn begin_active_tool_updates_existing_tool_id() {
        let first = std::time::Instant::now();
        let second = first + std::time::Duration::from_secs(1);
        let mut tools = Vec::new();

        upsert_active_tool(&mut tools, "tool-1", "Read", first);
        upsert_active_tool(&mut tools, "tool-1", "Bash", second);

        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "Bash");
        assert_eq!(tools[0].started_at, second);
    }
}
