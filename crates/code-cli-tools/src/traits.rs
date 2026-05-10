use async_trait::async_trait;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Permission mode controlling which tools require user approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionMode {
    /// Ask for all write tools
    Default,
    /// Allow file edits, ask for Bash/WebFetch/WebSearch/Agent
    AcceptEdits,
    /// Trust all tools — no permission prompts
    Bypass,
    /// Read-only tools only
    Plan,
}

impl PermissionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "accept-edits",
            Self::Bypass => "bypass",
            Self::Plan => "plan",
        }
    }

    /// All modes in cycle order (for Shift+Tab toggle).
    pub const ALL: [PermissionMode; 4] =
        [Self::Default, Self::AcceptEdits, Self::Bypass, Self::Plan];

    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::AcceptEdits,
            Self::AcceptEdits => Self::Bypass,
            Self::Bypass => Self::Plan,
            Self::Plan => Self::Default,
        }
    }
}

impl std::fmt::Display for PermissionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&str> for PermissionMode {
    fn from(s: &str) -> Self {
        match s {
            "bypass" | "on" | "auto" => Self::Bypass,
            "accept-edits" | "acceptEdits" | "edits" => Self::AcceptEdits,
            "plan" => Self::Plan,
            _ => Self::Default,
        }
    }
}

/// 도구 실행 컨텍스트
#[derive(Clone)]
pub struct ToolContext {
    pub cwd: PathBuf,
    pub session_id: String,
    pub permission_mode: PermissionMode,
    /// Tools that have been always-allowed by the user during this session.
    pub session_allowed: Vec<String>,
    /// Tools disabled by project config — these are rejected before execution.
    pub disabled_tools: Vec<String>,
    /// Tool whitelist contributed by active skills. `None` means unrestricted.
    pub allowed_tools: Option<Vec<String>>,
    /// Canonical files read during this session/turn context. Write/Edit use
    /// this to enforce the read-before-modify contract advertised to models.
    pub read_files: Vec<PathBuf>,
    /// Per-user-submission turn id. Set by `Engine::submit_with_content`
    /// and stable across the inner model-tool cycles in `run_turn_loop`.
    /// File-mutating tools attach this to their `edit_journal` entries so
    /// `/checkpoints` can group an entire turn's edits as one logical
    /// snapshot.
    ///
    /// Stamping policy by entry point:
    /// - Top-level user submission (`Engine::submit_with_content`): a fresh
    ///   UUID — primary case.
    /// - Sub-agent (`AgentTool::call`): inherits the parent's turn_id, so
    ///   the sub-agent's edits roll up under the user submission that
    ///   spawned it. `/undo-turn` on the parent reverts the sub-agent's
    ///   edits too.
    /// - Swarm agent (`run_swarm`): stamps a fresh per-agent UUID so
    ///   parallel tasks remain distinct in `/checkpoints`.
    /// - Cron task / other side channels: `None`. Such edits land in the
    ///   `(legacy)` group and are not eligible for `/undo-turn` as a unit.
    pub turn_id: Option<String>,
    /// Diff-approval mode (Cursor-style). Stacks on top of
    /// `permission_mode`: when `EditsOnly`, `Write`/`Edit` always prompt
    /// even in `AcceptEdits` mode so the user sees the diff first.
    /// Defaults to `Off` for backwards compatibility; the TUI raises it
    /// to `EditsOnly` at startup, and `--auto-approve` forces `Off`.
    pub approval_mode: crate::permissions::ApprovalMode,
    /// Optional live progress bridge for tools that run nested work.
    ///
    /// This is runtime-only state: it must not be persisted into sessions or
    /// carried through `ToolContextUpdate`.
    pub progress: Option<Arc<dyn ToolProgress>>,
    /// Optional interactive permission bridge for nested tool runtimes such as
    /// direct `AgentTool` sub-agents. Like `progress`, this is runtime-only
    /// state and must not be persisted into sessions.
    pub permission_tx: Option<tokio::sync::mpsc::UnboundedSender<PermissionPrompt>>,
    /// Optional interactive user-question bridge. Tools such as AskUser use
    /// this to pause the active turn and collect a free-form answer from the
    /// TUI instead of smuggling questions through normal conversation text.
    pub ask_user_tx: Option<tokio::sync::mpsc::UnboundedSender<AskUserPrompt>>,
}

impl fmt::Debug for ToolContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolContext")
            .field("cwd", &self.cwd)
            .field("session_id", &self.session_id)
            .field("permission_mode", &self.permission_mode)
            .field("session_allowed", &self.session_allowed)
            .field("disabled_tools", &self.disabled_tools)
            .field("allowed_tools", &self.allowed_tools)
            .field("read_files", &self.read_files)
            .field("turn_id", &self.turn_id)
            .field("approval_mode", &self.approval_mode)
            .field("progress", &self.progress.as_ref().map(|_| "<progress>"))
            .field(
                "permission_tx",
                &self.permission_tx.as_ref().map(|_| "<permission_tx>"),
            )
            .field(
                "ask_user_tx",
                &self.ask_user_tx.as_ref().map(|_| "<ask_user_tx>"),
            )
            .finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolContextUpdate {
    pub cwd: Option<PathBuf>,
    pub permission_mode: Option<PermissionMode>,
    pub read_files: Vec<PathBuf>,
}

impl ToolContext {
    pub fn apply_update(&mut self, update: &ToolContextUpdate) {
        if let Some(cwd) = &update.cwd {
            self.cwd = cwd.clone();
        }
        if let Some(permission_mode) = update.permission_mode {
            self.permission_mode = permission_mode;
        }
        for file in &update.read_files {
            if !self.read_files.iter().any(|known| known == file) {
                self.read_files.push(file.clone());
            }
        }
    }

    pub fn has_read_file(&self, path: &Path) -> bool {
        self.read_files.iter().any(|known| known == path)
    }
}

/// 도구 실행 결과
#[derive(Debug)]
pub struct ToolResult {
    pub output: ToolOutput,
    pub context_update: Option<ToolContextUpdate>,
}

/// 도구 출력 타입
#[derive(Debug, Clone)]
pub enum ToolOutput {
    Text(String),
    Error(String),
}

impl ToolResult {
    pub fn text(s: impl Into<String>) -> Self {
        Self {
            output: ToolOutput::Text(s.into()),
            context_update: None,
        }
    }

    pub fn error(s: impl Into<String>) -> Self {
        Self {
            output: ToolOutput::Error(s.into()),
            context_update: None,
        }
    }

    pub fn with_context_update(mut self, update: ToolContextUpdate) -> Self {
        self.context_update = Some(update);
        self
    }

    pub fn summary(&self) -> String {
        match &self.output {
            ToolOutput::Text(t) => {
                if t.len() > 200 {
                    let truncated: String = t.chars().take(200).collect();
                    format!("{}...", truncated)
                } else {
                    t.clone()
                }
            }
            ToolOutput::Error(e) => format!("[ERROR] {}", e),
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(&self.output, ToolOutput::Error(_))
    }

    pub fn content(&self) -> &str {
        match &self.output {
            ToolOutput::Text(t) => t,
            ToolOutput::Error(e) => e,
        }
    }
}

/// 권한 검사 결과
#[derive(Debug)]
pub enum PermissionResult {
    Allow,
    Deny { reason: String },
}

/// Interactive permission prompt sent to the TUI
pub struct PermissionPrompt {
    pub tool_name: String,
    pub description: String,
    pub input_summary: String,
    /// Richer payload for tools where a textual summary is insufficient
    /// (Edit/Write get a structured diff). Tools without a payload fall back
    /// to `input_summary`.
    pub payload: PermissionPayload,
    pub response_tx: tokio::sync::oneshot::Sender<PermissionAnswer>,
}

/// Interactive free-form question sent from a tool to the TUI.
pub struct AskUserPrompt {
    pub question: String,
    pub options: Vec<String>,
    pub response_tx: tokio::sync::oneshot::Sender<String>,
}

/// Optional structured payload for the permission prompt. The TUI uses this
/// to render a diff preview for file-modifying tools while keeping the
/// existing text-summary path for everything else.
#[derive(Debug, Clone)]
pub enum PermissionPayload {
    /// No structured payload — render `input_summary` as plain text.
    None,
    /// Edit-style payload: replace `old` with `new` inside `file_path`.
    EditDiff {
        file_path: String,
        old: String,
        new: String,
    },
    /// Write-style payload: write `contents` to `file_path`. `is_overwrite`
    /// distinguishes "create new file" from "overwrite existing file";
    /// when true, `previous_contents` carries what is being replaced.
    WriteFile {
        file_path: String,
        contents: String,
        previous_contents: String,
        is_overwrite: bool,
    },
}

impl PermissionPayload {
    /// Returns `true` for the `None` variant.
    pub fn is_none(&self) -> bool {
        matches!(self, PermissionPayload::None)
    }
}

/// User's response to a permission prompt
#[derive(Debug, Clone, PartialEq)]
pub enum PermissionAnswer {
    /// Allow this one time
    Allow,
    /// Allow and don't ask again for this tool (session)
    AlwaysAllow,
    /// Deny this execution
    Deny,
}

/// 도구 실행 진행 상황 리포터
pub trait ToolProgress: Send + Sync {
    fn report(&self, message: &str);
}

/// 기본 진행 리포터 (no-op)
pub struct NoopProgress;
impl ToolProgress for NoopProgress {
    fn report(&self, _message: &str) {}
}

/// Validate that a file path is within the allowed working directory.
///
/// For existing files, canonicalizes (resolving symlinks) and checks the prefix.
/// For new files (path doesn't exist yet), normalizes ".." components manually
/// and verifies the result is still within cwd.
pub fn validate_file_path(path: &Path, cwd: &Path) -> Result<PathBuf, String> {
    // Make absolute first
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };

    let cwd_canonical = cwd.canonicalize().map_err(|e| {
        format!(
            "Failed to resolve working directory {}: {}",
            cwd.display(),
            e
        )
    })?;

    // Try to canonicalize (resolves symlinks, .., etc.)
    if let Ok(canonical) = absolute.canonicalize() {
        if !canonical.starts_with(&cwd_canonical) {
            return Err(format!(
                "Access denied: {} is outside working directory {}",
                path.display(),
                cwd.display()
            ));
        }
        return Ok(canonical);
    }

    // File doesn't exist yet — normalize ".." components without relying on the filesystem
    let normalized = normalize_path(&absolute);
    let (existing_ancestor, missing_tail) =
        deepest_existing_ancestor(&normalized).ok_or_else(|| {
            format!(
                "Access denied: {} has no resolvable ancestor inside {}",
                path.display(),
                cwd.display()
            )
        })?;
    let ancestor_canonical = existing_ancestor
        .canonicalize()
        .map_err(|e| format!("Failed to resolve {}: {}", existing_ancestor.display(), e))?;

    if !ancestor_canonical.starts_with(&cwd_canonical) {
        return Err(format!(
            "Access denied: {} is outside working directory {}",
            path.display(),
            cwd.display()
        ));
    }

    let mut resolved = ancestor_canonical;
    for component in missing_tail.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                components.pop();
            }
            std::path::Component::CurDir => {}
            other => components.push(other),
        }
    }
    components.iter().collect()
}

fn deepest_existing_ancestor(path: &Path) -> Option<(PathBuf, Vec<std::ffi::OsString>)> {
    let mut current = path.to_path_buf();
    let mut missing_tail = Vec::new();
    while !current.exists() {
        let name = current.file_name()?.to_os_string();
        missing_tail.push(name);
        current = current.parent()?.to_path_buf();
    }
    Some((current, missing_tail))
}

/// 핵심 Tool trait
#[async_trait]
pub trait Tool: Send + Sync {
    /// 도구 이름
    fn name(&self) -> &str;

    /// 도구 설명
    fn description(&self) -> &str;

    /// JSON Schema 입력 스키마
    fn input_schema(&self) -> serde_json::Value;

    /// 도구 실행
    async fn call(&self, input: serde_json::Value, ctx: &ToolContext) -> ToolResult;

    /// 권한 검사
    async fn check_permissions(
        &self,
        _input: &serde_json::Value,
        _ctx: &ToolContext,
    ) -> PermissionResult {
        PermissionResult::Allow
    }

    /// 동시 실행 안전 여부
    fn is_concurrency_safe(&self) -> bool {
        false
    }

    /// 읽기 전용 여부
    fn is_read_only(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("code-cli-tools-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn validate_file_path_allows_new_file_inside_cwd() {
        let cwd = temp_dir();
        std::fs::create_dir_all(&cwd).unwrap();
        let resolved = validate_file_path(Path::new("src/new.txt"), &cwd).unwrap();

        assert!(resolved.starts_with(cwd.canonicalize().unwrap()));

        let _ = std::fs::remove_dir_all(cwd);
    }

    #[test]
    fn validate_file_path_rejects_parent_escape_for_new_file() {
        let root = temp_dir();
        let cwd = root.join("repo");
        std::fs::create_dir_all(&cwd).unwrap();

        let result = validate_file_path(Path::new("../outside.txt"), &cwd);

        assert!(result.is_err());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validate_file_path_rejects_absolute_path_outside_cwd() {
        let root = temp_dir();
        let cwd = root.join("repo");
        let outside = root.join("outside.txt");
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::write(&outside, "secret").unwrap();

        let result = validate_file_path(&outside, &cwd);

        assert!(result.is_err());

        let _ = std::fs::remove_dir_all(root);
    }
}
