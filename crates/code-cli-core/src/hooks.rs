//! Lifecycle hook system for code-cli.
//!
//! Hooks fire on well-known lifecycle events and run shell commands that can
//! observe, log, or veto the in-flight turn. The protocol is intentionally
//! simple but expressive enough to mirror what mature agent runtimes expose:
//!
//! 1. **Configuration sources**, merged in priority order:
//!    1. `.code-cli/settings.local.json` (developer-local, gitignored)
//!    2. `.code-cli/settings.json` (committed, team-shared)
//!    3. `.code-cli/hooks.toml` (legacy flat-array TOML)
//!    4. `SKILL.md` frontmatter (`hooks:` section, scoped to the skill file)
//! 2. **Stdin contract** - every hook receives a JSON document describing the
//!    event: `session_id`, `cwd`, `hook_event_name`, and event-specific fields
//!    such as `tool_name`, `tool_input`, `tool_response`, or `prompt`.
//! 3. **Stdout contract** - the hook may emit a JSON response. Recognized
//!    fields: `continue`, `stopReason`, `decision`, `reason`,
//!    `additionalContext`. Plain text is treated as a log-only success.
//! 4. **Exit codes** - `0` = success, `2` = block continuation, anything else
//!    = soft failure (logged, does not block).
//! 5. **Stderr** - captured and surfaced to the user as a toast/log line.
//!
//! # `settings.json` format (preferred)
//!
//! ```json
//! {
//!   "hooks": {
//!     "PreToolUse": [
//!       {
//!         "matcher": "Bash",
//!         "hooks": [
//!           { "type": "command", "command": "/path/to/check.sh", "timeout": 30 }
//!         ]
//!       }
//!     ],
//!     "UserPromptSubmit": [
//!       { "hooks": [ { "type": "command", "command": "echo 'submitted'" } ] }
//!     ]
//!   }
//! }
//! ```
//!
//! # `hooks.toml` (legacy, still supported)
//!
//! ```toml
//! [[pre_tool_use]]
//! command = "/path/to/check.sh"
//! matcher = "Bash"
//! timeout_secs = 30
//! ```

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

// === Events ===

/// Hook events that trigger shell commands.
///
/// Claude Code-compatible lifecycle events plus two code-cli-internal events
/// (`PreMessage` / `PostMessage`) that fire around each LLM API call within a
/// turn loop. External skills/configs may use either PascalCase or snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HookEvent {
    PreToolUse,
    PostToolUse,
    UserPromptSubmit,
    Notification,
    Stop,
    SubagentStop,
    PreCompact,
    SessionStart,
    SessionEnd,
    /// code-cli-only: fires before each LLM API call inside a turn.
    PreMessage,
    /// code-cli-only: fires after each completed assistant message.
    PostMessage,
}

impl HookEvent {
    pub fn as_pascal(&self) -> &'static str {
        match self {
            Self::PreToolUse => "PreToolUse",
            Self::PostToolUse => "PostToolUse",
            Self::UserPromptSubmit => "UserPromptSubmit",
            Self::Notification => "Notification",
            Self::Stop => "Stop",
            Self::SubagentStop => "SubagentStop",
            Self::PreCompact => "PreCompact",
            Self::SessionStart => "SessionStart",
            Self::SessionEnd => "SessionEnd",
            Self::PreMessage => "PreMessage",
            Self::PostMessage => "PostMessage",
        }
    }

    pub fn as_snake(&self) -> &'static str {
        match self {
            Self::PreToolUse => "pre_tool_use",
            Self::PostToolUse => "post_tool_use",
            Self::UserPromptSubmit => "user_prompt_submit",
            Self::Notification => "notification",
            Self::Stop => "stop",
            Self::SubagentStop => "subagent_stop",
            Self::PreCompact => "pre_compact",
            Self::SessionStart => "session_start",
            Self::SessionEnd => "session_end",
            Self::PreMessage => "pre_message",
            Self::PostMessage => "post_message",
        }
    }

    /// Backward-compat alias. Prefer `as_snake`/`as_pascal`.
    pub fn as_str(&self) -> &'static str {
        self.as_snake()
    }
}

fn parse_event_name(name: &str) -> Option<HookEvent> {
    match name {
        "PreToolUse" | "pre_tool_use" => Some(HookEvent::PreToolUse),
        "PostToolUse" | "post_tool_use" => Some(HookEvent::PostToolUse),
        "UserPromptSubmit" | "user_prompt_submit" => Some(HookEvent::UserPromptSubmit),
        "Notification" | "notification" => Some(HookEvent::Notification),
        "Stop" | "stop" => Some(HookEvent::Stop),
        "SubagentStop" | "subagent_stop" => Some(HookEvent::SubagentStop),
        "PreCompact" | "pre_compact" => Some(HookEvent::PreCompact),
        "SessionStart" | "session_start" => Some(HookEvent::SessionStart),
        "SessionEnd" | "session_end" => Some(HookEvent::SessionEnd),
        "PreMessage" | "pre_message" => Some(HookEvent::PreMessage),
        "PostMessage" | "post_message" => Some(HookEvent::PostMessage),
        _ => None,
    }
}

// === Definitions ===

/// A single hook definition.
///
/// Compatible with Claude Code's `{ type, command, timeout }` shape; code-cli
/// adds `matcher`/`tool_filter`/`blocking`/`name` for richer dispatch control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookDefinition {
    /// Optional human-readable name for UI display.
    #[serde(default)]
    pub name: Option<String>,
    /// Hook type - Claude Code only specifies "command".
    #[serde(default = "default_hook_type", rename = "type")]
    pub kind: String,
    /// Shell command to execute.
    pub command: String,
    /// Regex pattern matched against tool name for `PreToolUse` / `PostToolUse`.
    /// `None` = no filter. `"Bash"` = only Bash, `"^(Bash|Read)$"` = either.
    #[serde(default)]
    pub matcher: Option<String>,
    /// Legacy explicit allowlist of tool names. If both `matcher` and
    /// `tool_filter` are set, `matcher` wins.
    #[serde(default)]
    pub tool_filter: Vec<String>,
    /// Timeout in seconds. Accepts both `timeout` and `timeout_secs` keys.
    #[serde(default = "default_timeout", alias = "timeout")]
    pub timeout_secs: u64,
    /// Whether the caller awaits the hook before continuing.
    #[serde(default = "default_blocking")]
    pub blocking: bool,
}

fn default_hook_type() -> String {
    "command".to_string()
}

fn default_timeout() -> u64 {
    30
}

fn default_blocking() -> bool {
    false
}

// === Context (sent to hook on stdin) ===

/// Context payload passed to the hook process on stdin as JSON, and also
/// surfaced as environment variables for legacy hooks.
#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct HookContext {
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
    pub cwd: Option<String>,
    pub hook_event_name: Option<String>,
    pub tool_name: Option<String>,
    pub tool_input: Option<serde_json::Value>,
    pub tool_response: Option<serde_json::Value>,
    /// User input for `UserPromptSubmit`.
    pub prompt: Option<String>,
    /// Free-form additional fields provided by the caller.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

// === Response (parsed from hook stdout) ===

/// JSON response a hook may emit on stdout. All fields are optional.
///
/// - `continue: false` halts the turn loop with `stop_reason`.
/// - `decision: "block"` (or `"deny"`) prevents the action; `"approve"` allows it.
/// - `reason` accompanies a decision.
/// - `additional_context` is appended to system prompt for `UserPromptSubmit`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct HookResponse {
    #[serde(rename = "continue", default)]
    pub continue_: Option<bool>,
    #[serde(default, alias = "stopReason")]
    pub stop_reason: Option<String>,
    #[serde(default)]
    pub decision: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default, alias = "additionalContext")]
    pub additional_context: Option<String>,
}

impl HookResponse {
    /// Whether this response asks the turn loop to halt.
    pub fn halts(&self) -> bool {
        matches!(self.continue_, Some(false))
            || self.decision.as_deref().is_some_and(is_block_decision)
    }

    pub fn approves(&self) -> bool {
        self.decision.as_deref().is_some_and(is_approve_decision)
    }
}

fn is_block_decision(decision: &str) -> bool {
    decision.eq_ignore_ascii_case("block") || decision.eq_ignore_ascii_case("deny")
}

fn is_approve_decision(decision: &str) -> bool {
    decision.eq_ignore_ascii_case("approve") || decision.eq_ignore_ascii_case("allow")
}

// === Result (per-hook execution outcome) ===

#[derive(Debug, Clone)]
pub struct HookResult {
    pub event: HookEvent,
    pub command: String,
    pub success: bool,
    /// Captured stdout (raw text, may also parse as `HookResponse`).
    pub output: String,
    /// Captured stderr.
    pub stderr: String,
    pub exit_code: i32,
    /// True if the hook signaled "do not continue" (exit 2 or `continue: false`
    /// or `decision: "block"`).
    pub prevent_continuation: bool,
    /// Parsed structured response, if any.
    pub response: Option<HookResponse>,
}

// === Manager ===

/// Loaded hook table grouped by event.
#[derive(Debug, Default, Clone)]
pub struct HookManager {
    hooks: HashMap<HookEvent, Vec<HookDefinition>>,
}

impl HookManager {
    pub fn new(hooks: HashMap<HookEvent, Vec<HookDefinition>>) -> Self {
        Self { hooks }
    }

    /// Load hooks from a project directory. Reads, in priority order:
    ///   1. `.code-cli/settings.local.json`  (developer-local overrides)
    ///   2. `.code-cli/settings.json`        (committed team config)
    ///   3. `.code-cli/hooks.toml`           (legacy, still supported)
    ///
    /// Definitions are merged additively; later sources append after earlier ones.
    pub fn load_from_project(project_dir: &Path) -> Self {
        let mut manager = Self::default();
        let dir = project_dir.join(".code-cli");
        manager.load_settings_json(&dir.join("settings.local.json"));
        manager.load_settings_json(&dir.join("settings.json"));
        manager.load_hooks_toml(&dir.join("hooks.toml"));
        manager
    }

    /// Load Claude Code-style `settings.json` (`{ "hooks": { "Event": [{ "matcher", "hooks": [...] }] } }`).
    pub fn load_settings_json(&mut self, path: &Path) {
        if !path.exists() {
            return;
        }
        let raw = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read {}: {}", path.display(), e);
                return;
            }
        };
        let root: SettingsRoot = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Failed to parse {}: {}", path.display(), e);
                return;
            }
        };
        for (event_name, groups) in root.hooks {
            let Some(event) = parse_event_name(&event_name) else {
                tracing::warn!(
                    "Unknown hook event '{}' in {} - skipped",
                    event_name,
                    path.display()
                );
                continue;
            };
            for group in groups {
                for mut def in group.hooks {
                    if def.matcher.is_none() && group.matcher.is_some() {
                        def.matcher = group.matcher.clone();
                    }
                    self.hooks.entry(event).or_default().push(def);
                }
            }
        }
    }

    /// Load legacy `hooks.toml` flat-array style. Skipped silently if missing.
    pub fn load_hooks_toml(&mut self, path: &Path) {
        if !path.exists() {
            return;
        }
        let raw = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read {}: {}", path.display(), e);
                return;
            }
        };
        let parsed: HashMap<String, Vec<HookDefinition>> = match toml::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Failed to parse {}: {}", path.display(), e);
                return;
            }
        };
        for (event_name, defs) in parsed {
            let Some(event) = parse_event_name(&event_name) else {
                tracing::warn!(
                    "Unknown hook event '{}' in {} - skipped",
                    event_name,
                    path.display()
                );
                continue;
            };
            self.hooks.entry(event).or_default().extend(defs);
        }
    }

    /// Merge hooks declared in skill frontmatter into this manager.
    pub fn merge_skill_hooks(&mut self, registry: &crate::skills::SkillRegistry) {
        for skill in registry.all() {
            if skill.meta.hooks.is_empty() {
                continue;
            }
            for (event_name, defs) in &skill.meta.hooks {
                let Some(event) = parse_event_name(event_name) else {
                    tracing::warn!(
                        "Skill '{}' declared unknown hook event '{}' - skipped",
                        skill.meta.name,
                        event_name,
                    );
                    continue;
                };
                self.hooks
                    .entry(event)
                    .or_default()
                    .extend(defs.iter().cloned());
            }
        }
    }

    /// Fire all hooks registered for `event`. Blocking hooks are awaited;
    /// non-blocking hooks are spawned (their results are not captured).
    pub async fn fire(&self, event: HookEvent, context: &HookContext) -> Vec<HookResult> {
        let Some(defs) = self.hooks.get(&event) else {
            return Vec::new();
        };

        let mut results = Vec::new();
        let event_name = event.as_pascal().to_string();

        for def in defs {
            if !matches_tool(def, &context.tool_name) {
                continue;
            }
            // Always set hook_event_name if caller forgot.
            let mut ctx = context.clone();
            if ctx.hook_event_name.is_none() {
                ctx.hook_event_name = Some(event_name.clone());
            }

            if def.blocking {
                let result = execute_hook(event, def, &ctx).await;
                results.push(result);
            } else {
                let def = def.clone();
                let ctx = ctx.clone();
                tokio::spawn(async move {
                    let result = execute_hook(event, &def, &ctx).await;
                    if !result.success {
                        tracing::warn!(
                            "Non-blocking hook failed: {} - exit {}, stderr: {}",
                            result.command,
                            result.exit_code,
                            result.stderr
                        );
                    }
                });
            }
        }

        results
    }

    /// Convenience: fire and report whether any hook prevents continuation.
    pub async fn fire_check_continuation(
        &self,
        event: HookEvent,
        context: &HookContext,
    ) -> (Vec<HookResult>, bool) {
        let results = self.fire(event, context).await;
        let prevent = results.iter().any(|r| r.prevent_continuation);
        (results, prevent)
    }

    /// Convenience: fire `Stop` hooks and return whether they vetoed continuation.
    pub async fn fire_stop_hooks(&self, context: &HookContext) -> bool {
        let results = self.fire(HookEvent::Stop, context).await;
        results.iter().any(|r| r.prevent_continuation)
    }

    /// Returns true if at least one hook is registered for `event`.
    pub fn has_hooks(&self, event: HookEvent) -> bool {
        self.hooks.get(&event).is_some_and(|v| !v.is_empty())
    }

    /// Total number of registered hook definitions across all events.
    pub fn hook_count(&self) -> usize {
        self.hooks.values().map(|v| v.len()).sum()
    }

    /// Borrow all definitions registered for a single event.
    /// Returns an empty slice when no hook is configured.
    pub fn for_event(&self, event: HookEvent) -> &[HookDefinition] {
        self.hooks.get(&event).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Iterate over `(event, definitions)` pairs for every event that has at
    /// least one registered hook.
    pub fn entries(&self) -> impl Iterator<Item = (HookEvent, &[HookDefinition])> {
        self.hooks
            .iter()
            .filter(|(_, defs)| !defs.is_empty())
            .map(|(event, defs)| (*event, defs.as_slice()))
    }
}

fn matches_tool(def: &HookDefinition, tool_name: &Option<String>) -> bool {
    // No filter - matches everything.
    if def.matcher.is_none() && def.tool_filter.is_empty() {
        return true;
    }
    let Some(name) = tool_name else {
        // Filter set but no tool context - only fires for tool events.
        return false;
    };
    if let Some(pattern) = &def.matcher {
        // Treat the matcher as a simple substring or regex anchored on tool name.
        // We keep it lightweight: use regex if it contains regex metacharacters.
        if pattern_matches(pattern, name) {
            return true;
        }
        return false;
    }
    def.tool_filter.iter().any(|f| f == name)
}

fn pattern_matches(pattern: &str, text: &str) -> bool {
    // Fast path: literal match.
    if pattern == text {
        return true;
    }
    // If the pattern looks like a regex, try compiling. Fall back to literal contains.
    let looks_regex = pattern
        .chars()
        .any(|c| matches!(c, '^' | '$' | '*' | '+' | '|' | '(' | ')' | '[' | ']' | '?'));
    if looks_regex && let Ok(re) = regex::Regex::new(&anchored_regex(pattern)) {
        return re.is_match(text);
    }
    false
}

fn anchored_regex(pattern: &str) -> String {
    if pattern.starts_with('^') && pattern.ends_with('$') {
        pattern.to_string()
    } else {
        format!("^(?:{pattern})$")
    }
}

// === settings.json shape ===

#[derive(Debug, Default, Deserialize)]
struct SettingsRoot {
    #[serde(default)]
    hooks: HashMap<String, Vec<HookGroup>>,
}

#[derive(Debug, Deserialize)]
struct HookGroup {
    #[serde(default)]
    matcher: Option<String>,
    #[serde(default)]
    hooks: Vec<HookDefinition>,
}

// === Execution ===

/// Run a single hook with stdin JSON context, capturing stdout/stderr and
/// parsing a JSON response if present.
async fn execute_hook(event: HookEvent, def: &HookDefinition, ctx: &HookContext) -> HookResult {
    use tokio::io::AsyncWriteExt;
    use tokio::process::Command;

    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };

    let mut cmd = Command::new(shell);
    cmd.args([flag, &def.command]);
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    // Legacy env vars (backward compat). New hooks should read stdin JSON.
    if let Some(name) = &ctx.tool_name {
        cmd.env("TOOL_NAME", name);
    }
    if let Some(sid) = &ctx.session_id {
        cmd.env("SESSION_ID", sid);
    }
    if let Some(cwd) = &ctx.cwd {
        cmd.env("CWD", cwd);
    }
    cmd.env("HOOK_EVENT", event.as_pascal());

    let json_input = serde_json::to_string(ctx).unwrap_or_else(|_| "{}".to_string());

    let timeout = std::time::Duration::from_secs(def.timeout_secs);
    let exec = async {
        let mut child = cmd.spawn()?;
        if let Some(mut stdin) = child.stdin.take()
            && let Err(err) = stdin.write_all(json_input.as_bytes()).await
        {
            let _ = child.kill().await;
            return Err(err);
        }
        child.wait_with_output().await
    };

    match tokio::time::timeout(timeout, exec).await {
        Ok(Ok(output)) => {
            let exit_code = output.status.code().unwrap_or(1);
            let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            let response = parse_response(&stdout);
            let prevent = exit_code == 2 || response.as_ref().is_some_and(|r| r.halts());
            HookResult {
                event,
                command: def.command.clone(),
                success: output.status.success(),
                output: stdout,
                stderr,
                exit_code,
                prevent_continuation: prevent,
                response,
            }
        }
        Ok(Err(e)) => HookResult {
            event,
            command: def.command.clone(),
            success: false,
            output: String::new(),
            stderr: format!("Hook execution error: {}", e),
            exit_code: -1,
            prevent_continuation: false,
            response: None,
        },
        Err(_) => HookResult {
            event,
            command: def.command.clone(),
            success: false,
            output: String::new(),
            stderr: format!("Hook timed out after {}s", def.timeout_secs),
            exit_code: -1,
            prevent_continuation: false,
            response: None,
        },
    }
}

/// Parse stdout as `HookResponse`. Tolerates leading/trailing whitespace and
/// returns `None` if the text is not JSON (legacy "log only" hooks).
fn parse_response(stdout: &str) -> Option<HookResponse> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() || !trimmed.starts_with('{') {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}

// === Tests ===

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_event_names_in_both_cases() {
        assert_eq!(parse_event_name("PreToolUse"), Some(HookEvent::PreToolUse));
        assert_eq!(
            parse_event_name("pre_tool_use"),
            Some(HookEvent::PreToolUse)
        );
        assert_eq!(
            parse_event_name("UserPromptSubmit"),
            Some(HookEvent::UserPromptSubmit)
        );
        assert_eq!(parse_event_name("unknown"), None);
    }

    #[test]
    fn loads_settings_json_with_matcher_groups() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join(".code-cli");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.json"),
            r#"{
              "hooks": {
                "PreToolUse": [
                  {
                    "matcher": "Bash",
                    "hooks": [
                      { "type": "command", "command": "echo pre", "timeout": 10 }
                    ]
                  }
                ]
              }
            }"#,
        )
        .unwrap();

        let manager = HookManager::load_from_project(tmp.path());
        assert_eq!(manager.hook_count(), 1);
        assert!(manager.has_hooks(HookEvent::PreToolUse));
    }

    #[test]
    fn loads_legacy_hooks_toml_alongside_settings() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join(".code-cli");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.json"),
            r#"{ "hooks": { "PostToolUse": [ { "hooks": [ { "type": "command", "command": "echo a" } ] } ] } }"#,
        ).unwrap();
        std::fs::write(
            dir.join("hooks.toml"),
            "[[pre_tool_use]]\ncommand = \"echo b\"\n",
        )
        .unwrap();

        let manager = HookManager::load_from_project(tmp.path());
        assert!(manager.has_hooks(HookEvent::PreToolUse));
        assert!(manager.has_hooks(HookEvent::PostToolUse));
        assert_eq!(manager.hook_count(), 2);
    }

    #[test]
    fn matcher_filters_by_tool_name() {
        let def = HookDefinition {
            name: None,
            kind: "command".into(),
            command: "x".into(),
            matcher: Some("Bash".into()),
            tool_filter: vec![],
            timeout_secs: 5,
            blocking: false,
        };
        assert!(matches_tool(&def, &Some("Bash".into())));
        assert!(!matches_tool(&def, &Some("Read".into())));
    }

    #[test]
    fn matcher_supports_regex_alternation() {
        let def = HookDefinition {
            name: None,
            kind: "command".into(),
            command: "x".into(),
            matcher: Some("^(Bash|Read)$".into()),
            tool_filter: vec![],
            timeout_secs: 5,
            blocking: false,
        };
        assert!(matches_tool(&def, &Some("Bash".into())));
        assert!(matches_tool(&def, &Some("Read".into())));
        assert!(!matches_tool(&def, &Some("Write".into())));
    }

    #[test]
    fn matcher_regex_requires_full_tool_name_match() {
        let def = HookDefinition {
            name: None,
            kind: "command".into(),
            command: "x".into(),
            matcher: Some("Bash|Read".into()),
            tool_filter: vec![],
            timeout_secs: 5,
            blocking: false,
        };
        assert!(matches_tool(&def, &Some("Bash".into())));
        assert!(!matches_tool(&def, &Some("BashDanger".into())));
    }

    #[test]
    fn parse_response_handles_minimal_block_decision() {
        let r = parse_response("{ \"decision\": \"block\", \"reason\": \"nope\" }").unwrap();
        assert!(r.halts());
        assert_eq!(r.reason.as_deref(), Some("nope"));
    }

    #[test]
    fn parse_response_handles_approve_decision() {
        let r = parse_response("{ \"decision\": \"approve\" }").unwrap();
        assert!(r.approves());
        assert!(!r.halts());
    }

    #[test]
    fn parse_response_returns_none_for_plain_text() {
        assert!(parse_response("just a log line").is_none());
    }
}
