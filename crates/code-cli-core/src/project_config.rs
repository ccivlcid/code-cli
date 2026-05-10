use serde::{Deserialize, Serialize};
use std::path::Path;

/// Project-level configuration loaded from `.code-cli/project.toml`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectConfig {
    /// Project name (for display)
    #[serde(default)]
    pub name: String,

    /// Additional system prompt text (appended to base prompt)
    #[serde(default)]
    pub system_prompt: String,

    /// Tools that are disabled for this project
    #[serde(default)]
    pub disabled_tools: Vec<String>,

    /// Tools that are always auto-approved (bypass permission check)
    #[serde(default)]
    pub auto_approve_tools: Vec<String>,

    /// Maximum turns per conversation (overrides default 50)
    #[serde(default)]
    pub max_turns: Option<u32>,

    /// Custom slash command aliases
    /// e.g., { "test" = "run cargo test", "build" = "run cargo build --release" }
    #[serde(default)]
    pub aliases: std::collections::HashMap<String, String>,

    /// Files/patterns to exclude from tool access
    #[serde(default)]
    pub exclude_patterns: Vec<String>,

    /// Default model override for this project
    #[serde(default)]
    pub model: Option<String>,

    /// Default language override for this project
    #[serde(default)]
    pub language: Option<String>,

    /// Self-verification settings. When `verify.command` is non-empty and a
    /// turn ends with at least one file change, the engine runs the command
    /// and — depending on `on_failure` — either re-enters the turn loop with
    /// the failure inserted as a user message, asks the user, or simply
    /// surfaces the result without re-prompting the model.
    #[serde(default)]
    pub verify: VerifyConfig,

    /// Diff-approval gate settings (Cursor-style). Stacks on top of the
    /// runtime's `PermissionMode`: when `mode = "edits_only"`, even
    /// `AcceptEdits` mode prompts the user with a diff before applying
    /// `Write`/`Edit`. The TUI raises this to `edits_only` by default
    /// when the user has not explicitly set it; `--auto-approve` forces
    /// `off`.
    #[serde(default)]
    pub approval: ApprovalConfig,

    /// `[pen_edit]` settings for `/pen-edit` slash-command behavior.
    #[serde(default)]
    pub pen_edit: PenEditConfig,
}

/// `[pen_edit]` section in `.code-cli/project.toml`.
///
/// Currently exposes one map: variant keyword → canonical variant slug.
/// Extends the built-in 6-keyword dictionary in
/// `commands::pen_edit::parse` so teams can teach `/pen-edit` their own
/// screen vocabulary without recompiling. Keys are matched
/// case-insensitively against the user's idea text; the canonical value
/// becomes the file suffix (`{domain}-{variant}.jsx`).
///
/// ```toml
/// [pen_edit.variants]
/// 통계 = "stats"
/// 대시보드 = "dashboard"
/// 권한관리 = "permission"
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PenEditConfig {
    /// Project-defined variant keyword → canonical slug. Merged on top
    /// of the built-in dictionary (built-in is consulted first; project
    /// entries override built-in matches when both fire on the same
    /// keyword).
    #[serde(default)]
    pub variants: std::collections::HashMap<String, String>,
}

/// `[approval]` section in `.code-cli/project.toml`.
///
/// Example:
/// ```toml
/// [approval]
/// mode = "edits_only"   # "edits_only" | "all" | "off"
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApprovalConfig {
    /// `"edits_only"` (Cursor-style: diff prompt for Write/Edit only),
    /// `"all"` (prompt for any mutating tool), or `"off"` (no extra
    /// gating — pure `PermissionMode` semantics). Empty / unknown values
    /// resolve to `None`, letting the runtime pick its own default
    /// (TUI: `EditsOnly`; print/serve: `Off`).
    #[serde(default)]
    pub mode: String,
}

impl ApprovalConfig {
    /// Parse the configured mode string. Returns `None` when the user
    /// did not specify a value, so the runtime can apply its own
    /// default. Unknown strings also collapse to `None` to be forgiving.
    pub fn explicit_mode(&self) -> Option<code_cli_tools::permissions::ApprovalMode> {
        let trimmed = self.mode.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parsed = code_cli_tools::permissions::ApprovalMode::from(trimmed);
        // `from(garbage)` returns `Off`. Distinguish "user typed `off`"
        // (legitimate explicit choice) from "garbage / empty" so we don't
        // silently override the runtime default.
        let lower = trimmed.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "off" | "edits_only" | "edits-only" | "edits" | "all"
        ) {
            Some(parsed)
        } else {
            None
        }
    }
}

/// `[verify]` section in `.code-cli/project.toml`.
///
/// Example:
/// ```toml
/// [verify]
/// command = "cargo check --workspace"
/// on_failure = "feedback"   # "feedback" | "ask" | "off"
/// auto = true
/// max_iterations = 3
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyConfig {
    /// Shell command to run after a turn that touched files. Empty disables
    /// verification regardless of `auto`.
    #[serde(default)]
    pub command: String,
    /// `feedback` (default): inject failure output into a follow-up user
    /// turn so the model can fix it. `ask`: surface the failure to the user
    /// and stop. `off`: surface the result but never auto-re-prompt.
    #[serde(default = "default_on_failure")]
    pub on_failure: String,
    /// When `true`, the verify command runs automatically after every
    /// successful turn that touched files. When `false`, only `/verify`
    /// triggers it.
    #[serde(default = "default_auto")]
    pub auto: bool,
    /// Hard cap on consecutive verify→retry iterations within one user
    /// submission. Prevents the model from looping forever on a hopeless
    /// failure.
    #[serde(default = "default_max_iterations")]
    pub max_iterations: u32,
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self {
            command: String::new(),
            on_failure: default_on_failure(),
            auto: default_auto(),
            max_iterations: default_max_iterations(),
        }
    }
}

fn default_on_failure() -> String {
    "feedback".to_string()
}

fn default_auto() -> bool {
    true
}

fn default_max_iterations() -> u32 {
    3
}

/// Resolution of the `verify.on_failure` field after parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnVerifyFailure {
    /// Inject failure output as a follow-up user message and re-enter the
    /// turn loop, up to `max_iterations`.
    Feedback,
    /// Surface the failure to the user; do not auto-re-prompt.
    Ask,
    /// Verification is off — never run.
    Off,
}

impl VerifyConfig {
    /// Whether verification is enabled at all (non-empty command + parsed
    /// `on_failure` other than `off`).
    pub fn is_enabled(&self) -> bool {
        !self.command.trim().is_empty() && self.on_failure_mode() != OnVerifyFailure::Off
    }

    /// Parse the `on_failure` string into a typed enum. Unknown values fall
    /// back to `Feedback` so a typo doesn't silently disable the loop.
    pub fn on_failure_mode(&self) -> OnVerifyFailure {
        match self.on_failure.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" => OnVerifyFailure::Off,
            "ask" | "manual" => OnVerifyFailure::Ask,
            _ => OnVerifyFailure::Feedback,
        }
    }
}

impl ProjectConfig {
    /// Load project config from `.code-cli/project.toml` in the given directory.
    /// Returns default (empty) config if file doesn't exist or fails to parse.
    pub fn load(project_dir: &Path) -> Self {
        let path = project_dir.join(".code-cli").join("project.toml");
        if path.exists()
            && let Ok(content) = std::fs::read_to_string(&path)
        {
            match toml::from_str::<ProjectConfig>(&content) {
                Ok(config) => {
                    tracing::info!("Loaded project config from {}", path.display());
                    return config;
                }
                Err(e) => {
                    tracing::warn!("Failed to parse project config: {}", e);
                }
            }
        }
        Self::default()
    }

    /// Check if a tool is disabled for this project
    pub fn is_tool_disabled(&self, tool_name: &str) -> bool {
        self.disabled_tools.iter().any(|t| t == tool_name)
    }

    /// Check if a tool is auto-approved for this project
    pub fn is_tool_auto_approved(&self, tool_name: &str) -> bool {
        self.auto_approve_tools.iter().any(|t| t == tool_name)
    }

    /// Get alias expansion for a command, if any
    pub fn get_alias(&self, name: &str) -> Option<&str> {
        self.aliases.get(name).map(|s| s.as_str())
    }

    /// Format project config additions for system prompt
    pub fn format_for_prompt(&self) -> String {
        let mut parts = Vec::new();

        if !self.name.is_empty() {
            parts.push(format!("Project: {}", self.name));
        }
        if !self.system_prompt.is_empty() {
            parts.push(format!("\n{}", self.system_prompt));
        }
        if !self.disabled_tools.is_empty() {
            parts.push(format!(
                "\nDisabled tools (do not use): {}",
                self.disabled_tools.join(", ")
            ));
        }
        if !self.exclude_patterns.is_empty() {
            parts.push(format!(
                "\nExcluded file patterns (do not access): {}",
                self.exclude_patterns.join(", ")
            ));
        }

        if parts.is_empty() {
            String::new()
        } else {
            format!("\n{}\n", parts.join("\n"))
        }
    }
}
