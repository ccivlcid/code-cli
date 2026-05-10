//! Plain data types for the workspace state.
//!
//! No state machine logic lives here; the WorkspaceState struct and its
//! methods live in `state.rs`. Helper-only constructors on ActivityItem are
//! `pub(super)` so `state.rs` can build them; everything else is `pub(crate)`
//! for the renderers.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SidePanelTab {
    Activity,
    Files,
    Checks,
    Context,
}

impl SidePanelTab {
    pub(crate) const ALL: [Self; 4] = [Self::Activity, Self::Files, Self::Checks, Self::Context];

    pub(crate) fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub(crate) fn previous(self) -> Self {
        let idx = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActivityStatus {
    Running,
    Success,
    Error,
    Interrupted,
    Info,
}

impl ActivityStatus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Running => "RUN",
            Self::Success => "OK",
            Self::Error => "ERR",
            Self::Interrupted => "STOP",
            Self::Info => "INFO",
        }
    }

    pub(crate) fn is_terminal(self) -> bool {
        !matches!(self, Self::Running)
    }
}

#[derive(Clone)]
pub(crate) struct ActivityItem {
    pub(crate) id: u64,
    pub(crate) tool_use_id: Option<String>,
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(super) input_fingerprint: Option<String>,
    pub(crate) status: ActivityStatus,
    pub(crate) started_at: Option<Instant>,
    pub(crate) finished_at: Option<Instant>,
}

impl ActivityItem {
    pub(super) fn running(
        id: u64,
        tool_use_id: String,
        label: String,
        detail: String,
        input_fingerprint: Option<String>,
    ) -> Self {
        Self {
            id,
            tool_use_id: Some(tool_use_id),
            label,
            detail,
            input_fingerprint,
            status: ActivityStatus::Running,
            started_at: Some(Instant::now()),
            finished_at: None,
        }
    }

    pub(super) fn info(id: u64, label: String, detail: String) -> Self {
        let now = Instant::now();
        Self {
            id,
            tool_use_id: None,
            label,
            detail,
            input_fingerprint: None,
            status: ActivityStatus::Info,
            started_at: Some(now),
            finished_at: Some(now),
        }
    }

    pub(crate) fn elapsed(&self) -> Option<Duration> {
        let started_at = self.started_at?;
        let end = self.finished_at.unwrap_or_else(Instant::now);
        Some(end.saturating_duration_since(started_at))
    }

    pub(super) fn finish(&mut self, status: ActivityStatus, detail: String) {
        self.status = status;
        if !detail.is_empty() {
            self.detail = detail;
        }
        self.finished_at = Some(Instant::now());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileAction {
    Read,
    Create,
    Modify,
    Search,
    Other,
}

impl FileAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Read => "READ",
            Self::Create => "CREATE",
            Self::Modify => "MODIFY",
            Self::Search => "FIND",
            Self::Other => "FILE",
        }
    }
}

#[derive(Clone)]
pub(crate) struct FileActivity {
    pub(crate) tool_use_id: Option<String>,
    pub(crate) path: String,
    pub(crate) action: FileAction,
    pub(crate) count: u32,
    pub(crate) last_status: ActivityStatus,
    pub(crate) lines_added: usize,
    pub(crate) lines_removed: usize,
    pub(crate) preview: Option<String>,
    pub(crate) detail: Option<String>,
}

#[derive(Clone)]
pub(crate) struct CheckActivity {
    pub(crate) tool_use_id: Option<String>,
    pub(crate) command: String,
    pub(crate) status: ActivityStatus,
    pub(crate) summary: String,
    pub(crate) started_at: Instant,
    pub(crate) finished_at: Option<Instant>,
}

impl CheckActivity {
    pub(crate) fn elapsed(&self) -> Duration {
        self.finished_at
            .unwrap_or_else(Instant::now)
            .saturating_duration_since(self.started_at)
    }
}

#[derive(Clone)]
pub(crate) struct GraphActivity {
    pub(crate) tool_use_id: Option<String>,
    pub(crate) query: String,
    pub(crate) status: ActivityStatus,
    pub(crate) node_count: usize,
    pub(crate) edge_count: usize,
    pub(crate) file_count: usize,
    pub(crate) preview: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct TurnSummary {
    pub(crate) label: String,
    pub(crate) file_summary: String,
    pub(crate) elapsed: Option<Duration>,
    pub(crate) tokens: u32,
    pub(crate) checks_failed: u32,
}

pub(crate) struct Toast {
    pub(crate) message: String,
    pub(crate) expires_at: Instant,
}

impl Toast {
    pub(crate) fn new(message: String, ttl: Duration) -> Self {
        Self {
            message,
            expires_at: Instant::now() + ttl,
        }
    }

    /// Short-lived informational toast (~2 s). Use for confirmations the
    /// operator can safely miss — "settings saved", "session resumed".
    pub(crate) fn info(message: String) -> Self {
        Self::new(message, Duration::from_secs(2))
    }

    /// Medium-lived warning toast (~4 s). Use when the user probably needs
    /// to read it but no recovery action is required.
    #[allow(dead_code)]
    pub(crate) fn warn(message: String) -> Self {
        Self::new(message, Duration::from_secs(4))
    }

    /// Long-lived error toast (~6 s). Use for failures the operator must
    /// notice and act on (clipboard failure, save failure, etc.); the
    /// extra dwell time guards against the user blinking past the notice.
    pub(crate) fn error(message: String) -> Self {
        Self::new(message, Duration::from_secs(6))
    }
}
