//! Permission-mode + approval-mode auto-allow logic.
//!
//! `PermissionMode` (Default / Plan / AcceptEdits / Bypass) decides the
//! base policy. `ApprovalMode` is an *additive* gate stacked on top —
//! `EditsOnly` forces a prompt for `Write`/`Edit`/`MultiEdit` even in
//! `AcceptEdits`; `All` forces a prompt for any mutating tool even in
//! `Bypass`. The gate cannot grant permission a stricter `PermissionMode`
//! denied.

/// Diff-approval mode: an *additional* gate stacked on top of
/// `PermissionMode::AcceptEdits`. Lets the user demand "always show the
/// diff before editing" even in modes that would otherwise auto-allow
/// `Write`/`Edit`. The auto-allow logic for read-only tools is unaffected.
///
/// Maps to `[approval] mode = "edits_only" | "all" | "off"` in
/// `.code-cli/project.toml`. Default depends on the runtime: TUI defaults
/// to `EditsOnly` (Cursor-style diff UX), `print`/`serve` default to `Off`
/// (no interactive surface to host the prompt anyway).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ApprovalMode {
    /// Existing behavior: `should_auto_allow` decides solely from
    /// `PermissionMode`. No extra prompts.
    #[default]
    Off,
    /// Force a prompt for `Write` / `Edit` / `MultiEdit` regardless of
    /// `PermissionMode`. Other auto-allow rules unchanged.
    EditsOnly,
    /// Force a prompt for any mutating tool, regardless of permission
    /// mode. Read-only tools still auto-allow.
    All,
}

impl From<&str> for ApprovalMode {
    fn from(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "all" => Self::All,
            "edits_only" | "edits-only" | "edits" => Self::EditsOnly,
            _ => Self::Off,
        }
    }
}

/// Check if a tool operation should be auto-allowed based on the permission mode.
///
/// Returns `true` if the operation can proceed without asking the user.
pub fn should_auto_allow(
    tool_name: &str,
    is_read_only: bool,
    permission_mode: crate::traits::PermissionMode,
) -> bool {
    should_auto_allow_with_approval(tool_name, is_read_only, permission_mode, ApprovalMode::Off)
}

/// Like `should_auto_allow`, but stacks `approval_mode` on top:
///
/// - `ApprovalMode::Off` (default): pure `PermissionMode` semantics.
/// - `ApprovalMode::EditsOnly`: even in `AcceptEdits`, force a prompt for
///   `Write`/`Edit`/`MultiEdit` so the diff is visible before applying.
/// - `ApprovalMode::All`: force a prompt for any non-read-only tool. Even
///   `Bypass` mode still prompts (intentional — `--auto-approve` flag is
///   the explicit opt-out).
pub fn should_auto_allow_with_approval(
    tool_name: &str,
    is_read_only: bool,
    permission_mode: crate::traits::PermissionMode,
    approval_mode: ApprovalMode,
) -> bool {
    let base = match permission_mode {
        crate::traits::PermissionMode::Bypass => true,
        crate::traits::PermissionMode::Plan => is_read_only,
        crate::traits::PermissionMode::AcceptEdits => {
            // Auto-allow local read/navigation tools and file/task edits. Ask for
            // shell, network, agent, worktree, MCP, and any unknown mutating tool.
            matches!(
                tool_name,
                "Read"
                    | "Grep"
                    | "Glob"
                    | "LSP"
                    | "AskUser"
                    | "Write"
                    | "Edit"
                    | "TaskCreate"
                    | "TaskUpdate"
                    | "TaskGet"
                    | "TaskList"
                    | "EnterPlanMode"
                    | "ExitPlanMode"
                    | "GraphQuery"
                    | "Git"
            )
        }
        crate::traits::PermissionMode::Default => is_read_only,
    };
    if !base {
        return false;
    }
    if is_read_only {
        // Read-only tools always pass through — diff approval is about
        // mutations, not lookups.
        return true;
    }
    match approval_mode {
        ApprovalMode::Off => true,
        ApprovalMode::EditsOnly => !is_diff_targeted_tool(tool_name),
        ApprovalMode::All => false,
    }
}

/// Whether the given tool name is one of the file-mutating, diff-shaped
/// tools that `ApprovalMode::EditsOnly` should force a prompt for.
fn is_diff_targeted_tool(tool_name: &str) -> bool {
    matches!(tool_name, "Write" | "Edit" | "MultiEdit")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_mode_auto_allow_policy() {
        use crate::traits::PermissionMode;

        assert!(should_auto_allow("Read", true, PermissionMode::AcceptEdits));
        assert!(should_auto_allow(
            "Write",
            false,
            PermissionMode::AcceptEdits
        ));
        assert!(!should_auto_allow(
            "WebFetch",
            true,
            PermissionMode::AcceptEdits
        ));
        assert!(!should_auto_allow(
            "McpWrite",
            false,
            PermissionMode::AcceptEdits
        ));
        assert!(should_auto_allow("Read", true, PermissionMode::Default));
        assert!(!should_auto_allow("Write", false, PermissionMode::Default));
        assert!(should_auto_allow("Read", true, PermissionMode::Plan));
        assert!(!should_auto_allow("Write", false, PermissionMode::Plan));
    }

    #[test]
    fn approval_mode_edits_only_forces_prompt_for_write_in_accept_edits() {
        use crate::traits::PermissionMode;

        // Without approval gate: Write auto-allows in AcceptEdits.
        assert!(should_auto_allow_with_approval(
            "Write",
            false,
            PermissionMode::AcceptEdits,
            ApprovalMode::Off,
        ));
        // EditsOnly: same setup must now require a prompt.
        assert!(!should_auto_allow_with_approval(
            "Write",
            false,
            PermissionMode::AcceptEdits,
            ApprovalMode::EditsOnly,
        ));
        assert!(!should_auto_allow_with_approval(
            "Edit",
            false,
            PermissionMode::AcceptEdits,
            ApprovalMode::EditsOnly,
        ));
        // Read-only tools must keep auto-allowing — the gate is for diffs.
        assert!(should_auto_allow_with_approval(
            "Read",
            true,
            PermissionMode::AcceptEdits,
            ApprovalMode::EditsOnly,
        ));
    }

    #[test]
    fn approval_mode_all_forces_prompt_in_bypass_for_mutating_tools() {
        use crate::traits::PermissionMode;

        // Bypass + Off: any tool auto-allows.
        assert!(should_auto_allow_with_approval(
            "Bash",
            false,
            PermissionMode::Bypass,
            ApprovalMode::Off,
        ));
        // Bypass + All: mutating tools require a prompt; reads still pass.
        assert!(!should_auto_allow_with_approval(
            "Bash",
            false,
            PermissionMode::Bypass,
            ApprovalMode::All,
        ));
        assert!(should_auto_allow_with_approval(
            "Read",
            true,
            PermissionMode::Bypass,
            ApprovalMode::All,
        ));
    }

    #[test]
    fn approval_mode_does_not_unblock_plan_mode_writes() {
        use crate::traits::PermissionMode;

        // Even with ApprovalMode::Off, Plan mode still blocks mutations.
        // The approval gate is *additive*; it cannot grant permission
        // that PermissionMode denied.
        assert!(!should_auto_allow_with_approval(
            "Write",
            false,
            PermissionMode::Plan,
            ApprovalMode::Off,
        ));
    }

    #[test]
    fn approval_mode_from_str_is_case_and_alias_tolerant() {
        assert_eq!(ApprovalMode::from("edits_only"), ApprovalMode::EditsOnly);
        assert_eq!(ApprovalMode::from("EDITS-ONLY"), ApprovalMode::EditsOnly);
        assert_eq!(ApprovalMode::from(" Edits "), ApprovalMode::EditsOnly);
        assert_eq!(ApprovalMode::from("ALL"), ApprovalMode::All);
        assert_eq!(ApprovalMode::from(""), ApprovalMode::Off);
        assert_eq!(ApprovalMode::from("garbage"), ApprovalMode::Off);
    }
}
