use serde::{Deserialize, Serialize};

/// Permission modes
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionMode {
    /// Ask for every non-read-only tool (default)
    #[default]
    Default,
    /// Accept file edits without asking, ask for Bash
    AcceptEdits,
    /// Trust everything — no prompts
    BypassPermissions,
    /// Plan mode — read-only tools only, ask for everything else
    Plan,
}

impl PermissionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "accept-edits",
            Self::BypassPermissions => "bypass",
            Self::Plan => "plan",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Default),
            "accept-edits" | "acceptEdits" => Some(Self::AcceptEdits),
            "bypass" | "bypassPermissions" => Some(Self::BypassPermissions),
            "plan" => Some(Self::Plan),
            _ => None,
        }
    }

    /// Check if a tool needs permission in this mode.
    pub fn needs_permission(&self, tool_name: &str, is_read_only: bool) -> bool {
        match self {
            Self::BypassPermissions => false,
            Self::Plan => !is_read_only,
            Self::AcceptEdits => {
                // Accept file edits, but ask for Bash and other dangerous tools
                matches!(tool_name, "Bash" | "WebFetch" | "WebSearch" | "Agent")
            }
            Self::Default => !is_read_only,
        }
    }
}

/// Permission decision from user
#[derive(Debug, Clone, PartialEq)]
pub enum PermissionDecision {
    Allow,
    /// Allow this tool for the rest of the session
    AllowAlways,
    Deny,
}
