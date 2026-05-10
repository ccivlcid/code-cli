//! Slash commands — session lifecycle (clear, save, sessions, resume, help, compact).

use super::{PendingAction, SlashCommandItem, slash_command_items};
use crate::actions::reject_if_background_running;
use crate::*;

pub(super) fn cmd_clear(app: &mut App) {
    app.reset_conversation_runtime();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: i18n::t("msg.chat_cleared", app.lang()).to_string(),
    });
    app.scroll = 0;
    app.pending_action = Some(PendingAction::ClearMessages);
}

pub(super) fn cmd_compact(app: &mut App) {
    if reject_if_background_running(app) {
        return;
    }
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: i18n::t("msg.compacting", app.lang()).to_string(),
    });
    app.pending_action = Some(PendingAction::Compact);
}

pub(super) fn cmd_save(app: &mut App) {
    app.pending_action = Some(PendingAction::SaveSession);
}

pub(super) fn cmd_sessions(app: &mut App) {
    app.pending_action = Some(PendingAction::ListSessions);
}

pub(super) fn cmd_resume(app: &mut App, arg: &str) {
    if arg.is_empty() {
        open_session_picker(app);
    } else {
        app.pending_action = Some(PendingAction::LoadSession(arg.to_string()));
    }
}

fn open_session_picker(app: &mut App) {
    match code_cli_core::Session::list() {
        Ok(sessions) if sessions.is_empty() => {
            app.push_system_msg(i18n::t("msg.no_saved_sessions", app.lang()).to_string());
        }
        Ok(sessions) => {
            app.overlays.picker = Some(Picker {
                title: i18n::t("picker.resume_session", app.lang()).to_string(),
                selected: 0,
                scroll: 0,
                filter: String::new(),
                action: PickerAction::ResumeSession,
                items: sessions
                    .iter()
                    .map(crate::session_preview::session_picker_item)
                    .collect(),
            });
        }
        Err(e) => {
            app.push_system_msg(format!(
                "{}: {}",
                i18n::t("msg.session_list_failed", app.lang()),
                e
            ));
        }
    }
}

pub(super) fn cmd_debug(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        app.consensus_workflow = None;
        app.consensus_status = None;
        return;
    }
    let bug = arg.trim();
    if bug.is_empty() {
        // Mirror `/plan`: a single-purpose consensus workflow. No-arg form
        // shows usage rather than dumping internal state — diagnostic
        // information lives in the side panel and `/cost`.
        app.push_system_msg(i18n::t("msg.debug.usage", app.lang()).to_string());
        return;
    }
    let perspectives = debug_perspectives();
    let tasks: Vec<String> = perspectives
        .iter()
        .map(|perspective| build_debug_prompt(bug, perspective))
        .collect();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "\u{25B6} Debug: {} ({} read-only sub-agents)",
            bug,
            tasks.len()
        ),
    });
    app.set_turn_notice(
        ActivityStatus::Running,
        "Debugging with read-only agents",
        "Collecting distinct hypotheses before verification",
        None,
    );
    app.start_consensus_status(ConsensusKind::Debug, bug, tasks.len());
    app.consensus_workflow = Some(ConsensusWorkflow::Debug(bug.to_string()));
    app.pending_action = Some(PendingAction::Swarm {
        tasks,
        config: consensus_swarm_config(),
    });
}

fn debug_perspectives() -> [&'static str; 3] {
    [
        "Most likely root cause: the simplest explanation that matches all symptoms.",
        "Hidden failure mode: timing, race, stale state, or invariant violation.",
        "Environment and configuration: versions, env vars, feature flags, or external dependencies.",
    ]
}

fn build_debug_prompt(bug: &str, perspective: &str) -> String {
    format!(
        "You are a read-only debugging sub-agent. For the bug below, produce a short hypothesis: \
         (1) likely root cause, (2) reproduction steps (up to 4), (3) suspected file(s)/function(s), \
         (4) proposed fix outline.\n\
         Perspective: {perspective}\n\
         DO NOT execute commands and DO NOT modify files. Output the hypothesis only. If symptoms are vague, state your assumed scenario at the top.\n\n\
         Bug: {bug}"
    )
}

fn consensus_swarm_config() -> code_cli_core::swarm::SwarmConfig {
    code_cli_core::swarm::SwarmConfig {
        read_only: true,
        permission_mode_override: Some(code_cli_tools::PermissionMode::Plan),
        ..Default::default()
    }
}

pub(super) fn cmd_help(app: &mut App, arg: &str) {
    let arg = arg.trim();
    if arg.is_empty() {
        render_full_help(app);
    } else {
        render_help_for(app, arg);
    }
}

fn render_help_for(app: &mut App, query: &str) {
    let lang = app.lang().to_string();
    app.reload_skill_registry_from_disk();
    let items = slash_command_items(&lang, &app.skill_registry);
    let normalized = query.trim_start_matches('/');
    let target = format!("/{normalized}");
    if let Some(item) = items.iter().find(|i| i.name == target) {
        app.push_system_msg(format_command_detail(item));
        return;
    }
    let candidates = suggest_similar(normalized, &items);
    let body = if candidates.is_empty() {
        format!("Unknown command: {target}. Run /help for the full list.")
    } else {
        format!(
            "Unknown command: {target}. Did you mean: {}?",
            candidates.join(", ")
        )
    };
    app.push_system_msg(body);
}

fn format_command_detail(item: &SlashCommandItem) -> String {
    let args_label = if item.requires_input {
        "required (e.g. /name <args>)"
    } else {
        "none"
    };
    format!(
        "{}\n  {}\n  Args: {}",
        item.name, item.description, args_label
    )
}

/// Substring-based "did you mean" suggester: returns the names whose
/// trimmed-of-leading-slash form contains `query` as a substring (or
/// vice versa). Capped at 5 entries so a generic typo like `/p` does
/// not flood the output.
fn suggest_similar(query: &str, items: &[SlashCommandItem]) -> Vec<String> {
    let q = query.to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for item in items {
        let name = item.name.trim_start_matches('/').to_lowercase();
        if name.contains(&q) || q.contains(&name) {
            out.push(item.name.clone());
        }
    }
    out.truncate(5);
    out
}

fn render_full_help(app: &mut App) {
    app.reload_skill_registry_from_disk();
    let lang = app.lang().to_string();
    let lines: Vec<String> = slash_command_items(&lang, &app.skill_registry)
        .into_iter()
        .map(|cmd| format!("  {:12} {}", cmd.name, cmd.description))
        .collect();
    // Each shortcut row is built from i18n so the descriptions read in the
    // user's language. Keys are kept in one place (i18n.rs) so adding a new
    // shortcut is a single-file change. The list is intentionally a
    // superset of the floating `?` overlay so /help in chat history serves
    // as a permanent reference even after the overlay closes.
    let shortcuts = [
        ("?            ", i18n::t("help.shortcut_help", &lang)),
        ("Shift+Tab    ", i18n::t("help.shortcut_perm_mode", &lang)),
        ("Ctrl+P       ", i18n::t("help.shortcut_palette", &lang)),
        ("Ctrl+B       ", i18n::t("help.shortcut_workspace", &lang)),
        ("Ctrl+T       ", i18n::t("help.shortcut_tool_output", &lang)),
        ("Ctrl+R       ", i18n::t("help.shortcut_history", &lang)),
        ("Ctrl+F       ", i18n::t("help.shortcut_search", &lang)),
        ("Ctrl+S       ", i18n::t("help.shortcut_export", &lang)),
        ("Ctrl+E       ", i18n::t("help.shortcut_clipboard", &lang)),
        (
            "Alt+Up/Down  ",
            i18n::t("help.shortcut_input_history", &lang),
        ),
        (
            "Ctrl+1..4    ",
            i18n::t("help.shortcut_workspace_tabs", &lang),
        ),
        (
            "Alt+[ / ]    ",
            i18n::t("help.shortcut_workspace_cycle", &lang),
        ),
        (
            "Ctrl+O       ",
            i18n::t("help.shortcut_tool_collapse", &lang),
        ),
    ];
    let shortcut_lines: Vec<String> = shortcuts
        .iter()
        .map(|(combo, desc)| format!("  {combo}{desc}"))
        .collect();
    // Mouse rows live in their own list so the keyboard table aligns
    // cleanly without padding for chord names that don't apply.
    let mouse_rows = [
        i18n::t("help.mouse_wheel", &lang),
        i18n::t("help.mouse_drag", &lang),
        i18n::t("help.mouse_pill", &lang),
    ];
    let mouse_lines: Vec<String> = mouse_rows.iter().map(|row| format!("  {row}")).collect();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "{}\n{}\n\n{}\n{}\n\n{}\n{}",
            i18n::t("help.commands_header", &lang),
            lines.join("\n"),
            i18n::t("help.shortcuts_header", &lang),
            shortcut_lines.join("\n"),
            i18n::t("help.mouse_header", &lang),
            mouse_lines.join("\n"),
        ),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, description: &str, requires_input: bool) -> SlashCommandItem {
        SlashCommandItem {
            name: name.to_string(),
            description: description.to_string(),
            requires_input,
        }
    }

    #[test]
    fn suggest_similar_returns_substring_matches() {
        let items = vec![
            item("/implement", "Implement a task", true),
            item("/help", "Show help", true),
            item("/agents", "List agents", false),
        ];

        let hits = suggest_similar("imp", &items);
        assert_eq!(hits, vec!["/implement"]);
    }

    #[test]
    fn suggest_similar_picks_up_typos_via_substring_either_direction() {
        let items = vec![
            item("/implement", "Implement", true),
            item("/run", "Run", false),
        ];

        // User typed `/runn` (typo) — `/run` is contained in `runn`
        // (q.contains(name) branch).
        let hits = suggest_similar("runn", &items);
        assert!(hits.contains(&"/run".to_string()));
    }

    #[test]
    fn suggest_similar_caps_results_at_five() {
        let items: Vec<SlashCommandItem> = (0..10)
            .map(|n| item(&format!("/foo{n}"), "x", false))
            .collect();
        let hits = suggest_similar("foo", &items);
        assert_eq!(hits.len(), 5);
    }

    #[test]
    fn suggest_similar_returns_empty_for_empty_query() {
        let items = vec![item("/help", "x", false)];
        assert!(suggest_similar("", &items).is_empty());
    }

    #[test]
    fn format_command_detail_renders_name_description_and_args_label() {
        let detail = format_command_detail(&item("/implement", "Run a task", true));
        assert!(detail.starts_with("/implement"));
        assert!(detail.contains("Run a task"));
        assert!(detail.contains("Args: required"));
    }

    #[test]
    fn format_command_detail_marks_no_arg_commands_as_none() {
        let detail = format_command_detail(&item("/agents", "List agents", false));
        assert!(detail.contains("Args: none"));
    }

    #[test]
    fn debug_perspectives_are_distinct() {
        let perspectives = debug_perspectives();

        assert_eq!(perspectives.len(), 3);
        assert_ne!(perspectives[0], perspectives[1]);
        assert_ne!(perspectives[1], perspectives[2]);
    }

    #[test]
    fn build_debug_prompt_is_read_only_and_includes_perspective() {
        let prompt = build_debug_prompt("retry fails", "Hidden failure mode");

        assert!(prompt.contains("Hidden failure mode"));
        assert!(prompt.contains("retry fails"));
        assert!(prompt.contains("DO NOT execute commands"));
        assert!(prompt.contains("DO NOT modify files"));
    }

    #[test]
    fn consensus_swarm_config_forces_read_only_plan_mode() {
        let config = consensus_swarm_config();

        assert!(config.read_only);
        assert_eq!(
            config.permission_mode_override,
            Some(code_cli_tools::PermissionMode::Plan)
        );
    }
}
