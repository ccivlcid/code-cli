//! Slash command processing - types, dispatcher, palette entry, per-category handlers.

mod agents;
mod approve;
pub(crate) mod auth_setup;
mod breakdown;
mod changes;
mod cron;
mod hook;
mod implement;
mod init;
mod interview;
mod jobs;
mod locale;
mod mcp;
mod memory;
mod model;
pub(crate) mod model_discovery;
mod paste;
mod pen_edit;
pub(crate) use pen_edit::{
    PenPrepOutcome, apply_pen_edit_conflict_selection, apply_pen_edit_variant_selection,
};
mod pet;
pub(crate) mod plan_pipeline;
mod prd;
mod provider;
mod provider_picker;
pub(crate) mod ralph;
mod reindex;
mod session;
mod skill;
mod stats;
mod status;
mod swarm;
mod talk;
mod undo;
mod verify;
mod view;
mod whisper;

use crate::*;

pub(crate) use approve::{apply_approval_policy, cycle_approval_policy};
pub(crate) use model::open_model_picker_with_cache;
pub(crate) use paste::try_paste_clipboard_image;
pub(crate) use pet::apply_pet_selection;
pub(crate) use plan_pipeline::{
    apply_plan_pipeline_selection, maybe_continue_plan_pipeline, open_plan_pipeline_setup,
    restore_plan_pipeline_runtime, try_start_plan_pipeline,
};
pub(crate) use provider::apply_provider_change;
pub(crate) use swarm::retry_failed_subagents;
pub(crate) use undo::refresh_undo_pending_count;

#[allow(dead_code)]
pub(crate) struct SlashCommand {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) has_args: bool,
}

#[derive(Clone)]
pub(crate) struct SlashCommandItem {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) requires_input: bool,
}

pub(crate) const SLASH_COMMANDS: &[SlashCommand] = &[
    SlashCommand {
        name: "/exit",
        description: "Exit code-cli",
        has_args: false,
    },
    SlashCommand {
        name: "/clear",
        description: "Clear chat history",
        has_args: false,
    },
    SlashCommand {
        name: "/model",
        description: "Show or change model",
        has_args: true,
    },
    SlashCommand {
        name: "/provider",
        description: "Show or change provider",
        has_args: true,
    },
    SlashCommand {
        name: "/help",
        description: "Show available commands; /help <name> for details",
        has_args: true,
    },
    SlashCommand {
        name: "/compact",
        description: "Summarize conversation (reduce tokens)",
        has_args: false,
    },
    SlashCommand {
        name: "/save",
        description: "Save current session to disk",
        has_args: false,
    },
    SlashCommand {
        name: "/sessions",
        description: "List saved sessions",
        has_args: false,
    },
    SlashCommand {
        name: "/resume",
        description: "Resume a saved session by ID",
        has_args: true,
    },
    SlashCommand {
        name: "/approve",
        description: "Approval policy: bypass/accept-edits/default/plan",
        has_args: true,
    },
    SlashCommand {
        name: "/plan",
        description: "Plan & execute a task with 3-agent consensus",
        has_args: true,
    },
    SlashCommand {
        name: "/run",
        description: "Execute a synthesis queued by `/plan --review`",
        has_args: false,
    },
    SlashCommand {
        name: "/cancel-plan",
        description: "Discard a synthesis queued by `/plan --review`",
        has_args: false,
    },
    SlashCommand {
        name: "/replan",
        description: "Discard the queued synthesis and re-plan with feedback: /replan <feedback>",
        has_args: true,
    },
    SlashCommand {
        name: "/agents",
        description: "List the seed sub-agent roles available to the Agent tool",
        has_args: false,
    },
    SlashCommand {
        name: "/status",
        description: "Show task breakdown progress: /status [slug]",
        has_args: true,
    },
    SlashCommand {
        name: "/implement",
        description: "Implement a task from a /breakdown plan: /implement <slug> [task_id]",
        has_args: true,
    },
    SlashCommand {
        name: "/jobs",
        description: "Show every background activity currently in flight",
        has_args: false,
    },
    SlashCommand {
        name: "/auto",
        description: "Autonomous mode: keep working until DONE",
        has_args: true,
    },
    SlashCommand {
        name: "/cost",
        description: "Show token usage for this session",
        has_args: false,
    },
    SlashCommand {
        name: "/memory",
        description: "List or manage project memories",
        has_args: true,
    },
    SlashCommand {
        name: "/swarm",
        description: "Preview swarm tasks before running",
        has_args: true,
    },
    SlashCommand {
        name: "/subagent",
        description: "Run delegated sub-agents: /subagent [N] <task>",
        has_args: true,
    },
    SlashCommand {
        name: "/theme",
        description: "Toggle dark/light theme",
        has_args: false,
    },
    SlashCommand {
        name: "/language",
        description: "Change response language",
        has_args: true,
    },
    SlashCommand {
        name: "/ralph",
        description: "Self-referential loop until DONE: /ralph <task>",
        has_args: true,
    },
    SlashCommand {
        name: "/mcp",
        description: "Open MCP server manager",
        has_args: false,
    },
    SlashCommand {
        name: "/init",
        description: "Analyze repo and write AGENTS.md",
        has_args: true,
    },
    SlashCommand {
        name: "/interview",
        description: "Socratic deep interview to crystallize a vague idea into a spec",
        has_args: true,
    },
    SlashCommand {
        name: "/prd",
        description: "Lean PRD writer with interactive Q&A and Graph context: /prd <idea>",
        has_args: true,
    },
    SlashCommand {
        name: "/breakdown",
        description: "Turn a PRD into a task list: /breakdown [slug | path]",
        has_args: true,
    },
    SlashCommand {
        name: "/pen-edit",
        description: "Open pen-pwa dashboard and design a screen (smart auto-open)",
        has_args: true,
    },
    SlashCommand {
        name: "/pen-edit-no-open",
        description: "Design a pen-pwa screen without auto-launching the Tauri dashboard (URL only)",
        has_args: true,
    },
    SlashCommand {
        name: "/whisper",
        description: "Queue a message that joins after the current response finishes",
        has_args: true,
    },
    SlashCommand {
        name: "/talk",
        description: "Interrupt the current response and start a new turn now",
        has_args: true,
    },
    // `/paste` intentionally omitted from SLASH_COMMANDS — the same flow
    // is wired to Ctrl+V via `try_image_paste_fallback` in event/mod.rs,
    // so the slash command would just clutter the palette. The dispatcher
    // still recognises `/paste` (see `is_known_command`) for users who
    // type it explicitly.
    SlashCommand {
        name: "/debug",
        description: "Debug & fix a bug with 3-agent consensus",
        has_args: true,
    },
    SlashCommand {
        name: "/undo",
        description: "Revert the most recent file Write/Edit",
        has_args: false,
    },
    SlashCommand {
        name: "/verify",
        description: "Run [verify].command from project.toml",
        has_args: false,
    },
    SlashCommand {
        name: "/changes",
        description: "View file changes with diffs",
        has_args: false,
    },
    SlashCommand {
        name: "/stats",
        description: "Show tool usage and graph efficiency for this session",
        has_args: false,
    },
    SlashCommand {
        name: "/view",
        description: "Open a file in a read-only overlay",
        has_args: true,
    },
    SlashCommand {
        name: "/pet",
        description: "Choose prompt mascot: cute, cool, hyper",
        has_args: true,
    },
    SlashCommand {
        name: "/skills",
        description: "Open the skill guide & registry overlay",
        has_args: false,
    },
];

pub(crate) enum PendingAction {
    SaveSession,
    LoadSession(String),
    ListSessions,
    ClearMessages,
    Compact,
    Swarm {
        tasks: Vec<String>,
        config: code_cli_core::swarm::SwarmConfig,
    },
    /// Submit an alias-expanded message to the engine
    AliasSubmit(String),
    /// Submit a generated/internal prompt to the engine while showing a
    /// short operator-facing message in the transcript.
    HiddenSubmit {
        prompt: String,
        display: String,
    },
    /// Submit a one-shot skill body while applying that skill's metadata for
    /// this turn.
    SkillSubmit {
        name: String,
        body: String,
    },
    CronList,
    CronRemove(String),
    McpList,
    McpAdd {
        name: String,
        config: code_cli_core::config::McpServerConfig,
    },
    McpEdit {
        name: String,
        config: code_cli_core::config::McpServerConfig,
    },
    McpRemove(String),
    McpReload(Option<String>),
    Reindex {
        handle: std::sync::Arc<code_cli_index::GraphHandle>,
        lang: String,
    },
    /// Cancel the in-flight turn (if any) and queue this message as the next
    /// user input. Used by `/talk` to interject mid-turn.
    TalkInterject(String),
}

pub(crate) fn update_menu(app: &mut App) {
    app.reload_skill_registry_from_disk();
    let query = app.input.to_lowercase();
    let all = slash_command_items(app.lang(), &app.skill_registry);
    let mut ranked: Vec<(usize, SlashCommandItem)> = all
        .into_iter()
        .enumerate()
        .filter(|(_, cmd)| command_item_matches(cmd, &query))
        .map(|(idx, cmd)| {
            let favorite_pos = app.command_favorites.iter().position(|i| i == &cmd.name);
            let recent_pos = app.command_recents.iter().position(|i| i == &cmd.name);
            (
                crate::command_palette::command_palette_rank(idx, favorite_pos, recent_pos),
                cmd,
            )
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    app.menu_items = ranked.into_iter().map(|(_, cmd)| cmd).collect();
    if app.menu_selected >= app.menu_items.len() {
        app.menu_selected = app.menu_items.len().saturating_sub(1);
    }
    app.menu_scroll = 0;
    if app.menu_items.is_empty() {
        app.menu_visible = false;
    }
}

pub(crate) fn slash_command_items(
    lang: &str,
    skills: &code_cli_core::skills::SkillRegistry,
) -> Vec<SlashCommandItem> {
    let mut items: Vec<SlashCommandItem> = SLASH_COMMANDS
        .iter()
        .map(|cmd| SlashCommandItem {
            name: cmd.name.to_string(),
            description: i18n::cmd_desc(&cmd.name[1..], lang).to_string(),
            requires_input: command_requires_input(cmd.name),
        })
        .collect();
    items.extend(skill_command_items(skills));
    items
}

pub(crate) fn skill_command_items(
    skills: &code_cli_core::skills::SkillRegistry,
) -> Vec<SlashCommandItem> {
    skills.all().filter_map(skill_command_item).collect()
}

fn skill_command_item(skill: &code_cli_core::skills::Skill) -> Option<SlashCommandItem> {
    let name = skill.meta.name.trim();
    if name.is_empty() || name.starts_with('/') || name.chars().any(char::is_whitespace) {
        return None;
    }
    let command = format!("/{name}");
    if is_known_command(&command) {
        return None;
    }
    let description = if skill.meta.description.trim().is_empty() {
        "Skill".to_string()
    } else {
        format!("Skill: {}", skill.meta.description.trim())
    };
    Some(SlashCommandItem {
        name: command,
        description,
        requires_input: false,
    })
}

pub(crate) fn command_requires_input(command: &str) -> bool {
    matches!(
        command,
        "/remember"
            | "/forget"
            | "/swarm"
            | "/subagent"
            | "/ralph"
            | "/auto"
            | "/init"
            | "/interview"
            | "/prd"
            | "/pen-edit"
            | "/pen-edit-no-open"
            | "/plan"
            | "/debug"
            | "/swarm-run"
            | "/whisper"
            | "/talk"
    )
}

pub(crate) fn command_item_matches(cmd: &SlashCommandItem, query: &str) -> bool {
    let normalized = query.trim().trim_start_matches('/').to_lowercase();
    if normalized.is_empty() {
        return true;
    }
    let name = cmd.name.trim_start_matches('/').to_lowercase();
    let desc = cmd.description.to_lowercase();
    name.contains(&normalized) || desc.contains(&normalized)
}

#[cfg(test)]
pub(crate) fn command_matches_for_test(cmd: &SlashCommand, query: &str, lang: &str) -> bool {
    let normalized = query.trim().trim_start_matches('/').to_lowercase();
    if normalized.is_empty() {
        return true;
    }
    let name = cmd.name.trim_start_matches('/').to_lowercase();
    let desc = i18n::cmd_desc(&name, lang).to_lowercase();
    name.contains(&normalized) || desc.contains(&normalized)
}

/// Process a slash command. Returns `true` when the app should exit.
pub(crate) fn handle_slash_command(app: &mut App, input: &str) -> bool {
    let parts: Vec<&str> = input.trim().splitn(2, ' ').collect();
    let cmd = parts[0];
    let arg = parts.get(1).map(|s| s.trim()).unwrap_or("");

    if is_known_command(cmd) {
        app.record_command_use(if cmd == "/quit" { "/exit" } else { cmd });
        return dispatch_known_command(app, cmd, arg);
    }

    if try_dispatch_alias(app, cmd) {
        return false;
    }

    app.reload_skill_registry_from_disk();
    if skill::try_dispatch_skill_as_command(app, cmd) {
        app.record_command_use(cmd);
        return false;
    }

    dispatch_known_command(app, cmd, arg)
}

fn is_known_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "/exit"
            | "/quit"
            | "/clear"
            | "/model"
            | "/provider"
            | "/help"
            | "/compact"
            | "/save"
            | "/sessions"
            | "/resume"
            | "/approve"
            | "/plan"
            | "/run"
            | "/cancel-plan"
            | "/replan"
            | "/agents"
            | "/status"
            | "/implement"
            | "/jobs"
            | "/auto"
            | "/cost"
            | "/remember"
            | "/forget"
            | "/memory"
            | "/swarm"
            | "/swarm-run"
            | "/subagent"
            | "/retry-subagents"
            | "/theme"
            | "/language"
            | "/ralph"
            | "/cron"
            | "/skill"
            | "/skills"
            | "/hook"
            | "/mcp"
            | "/init"
            | "/interview"
            | "/prd"
            | "/breakdown"
            | "/pen-edit"
            | "/pen-edit-no-open"
            | "/whisper"
            | "/talk"
            | "/paste"
            | "/reindex"
            | "/debug"
            | "/undo"
            | "/undo-turn"
            | "/checkpoints"
            | "/verify"
            | "/changes"
            | "/stats"
            | "/view"
            | "/pet"
    )
}

fn can_dispatch_alias(cmd: &str) -> bool {
    !is_known_command(cmd)
}

fn try_dispatch_alias(app: &mut App, cmd: &str) -> bool {
    if !can_dispatch_alias(cmd) {
        return false;
    }

    let alias_key = cmd.trim_start_matches('/');
    let Some(expansion) = app.engine.project_config.get_alias(alias_key) else {
        return false;
    };
    let expansion = expansion.to_string();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!("Alias: /{} - {}", alias_key, expansion),
    });
    app.pending_action = Some(PendingAction::AliasSubmit(expansion));
    true
}

fn dispatch_known_command(app: &mut App, cmd: &str, arg: &str) -> bool {
    match cmd {
        "/exit" | "/quit" => return true,
        "/clear" => session::cmd_clear(app),
        "/model" => model::cmd_model(app, arg),
        "/provider" => provider::cmd_provider(app, arg),
        "/help" => session::cmd_help(app, arg),
        "/compact" => session::cmd_compact(app),
        "/save" => session::cmd_save(app),
        "/sessions" => session::cmd_sessions(app),
        "/resume" => session::cmd_resume(app, arg),
        "/approve" => approve::cmd_approve(app, arg),
        "/plan" => approve::cmd_plan(app, arg),
        "/run" => approve::cmd_run(app),
        "/cancel-plan" => approve::cmd_cancel_plan(app),
        "/replan" => approve::cmd_replan(app, arg),
        "/agents" => agents::cmd_agents(app),
        "/status" => status::cmd_status(app, arg),
        "/implement" => implement::cmd_implement(app, arg),
        "/jobs" => jobs::cmd_jobs(app),
        "/auto" => ralph::cmd_auto(app, arg),
        "/cost" => approve::cmd_cost(app),
        "/remember" => memory::cmd_remember(app, arg),
        "/forget" => memory::cmd_forget(app, arg),
        "/memory" => memory::cmd_memory(app, arg),
        "/swarm" => swarm::cmd_swarm(app, arg),
        "/swarm-run" => swarm::cmd_swarm_run(app, arg),
        "/subagent" => swarm::cmd_subagent(app, arg),
        "/retry-subagents" => swarm::cmd_retry_subagents(app),
        "/theme" => locale::cmd_theme(app),
        "/language" => locale::cmd_language(app, arg),
        "/ralph" => ralph::cmd_ralph(app, arg),
        "/cron" => cron::cmd_cron(app, arg),
        "/skill" => skill::cmd_skill(app, arg),
        "/skills" => skill::cmd_skills_overlay(app),
        "/hook" => hook::cmd_hook(app, arg),
        "/mcp" => mcp::cmd_mcp(app, arg),
        "/init" => init::cmd_init(app, arg),
        "/interview" => interview::cmd_interview(app, arg),
        "/prd" => prd::cmd_prd(app, arg),
        "/breakdown" => breakdown::cmd_breakdown(app, arg),
        "/pen-edit" => pen_edit::cmd_pen_edit(app, arg),
        "/pen-edit-no-open" => pen_edit::cmd_pen_edit_no_open(app, arg),
        "/whisper" => whisper::cmd_whisper(app, arg),
        "/talk" => talk::cmd_talk(app, arg),
        "/paste" => paste::cmd_paste(app, arg),
        "/reindex" => reindex::cmd_reindex(app, arg),
        "/debug" => session::cmd_debug(app, arg),
        "/undo" => undo::cmd_undo(app),
        "/undo-turn" => undo::cmd_undo_turn(app),
        "/checkpoints" => undo::cmd_checkpoints(app),
        "/verify" => verify::cmd_verify(app, arg),
        "/changes" => changes::cmd_changes(app),
        "/stats" => stats::cmd_stats(app),
        "/view" => view::cmd_view(app, arg),
        "/pet" => pet::cmd_pet(app, arg),
        _ => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: format!("{} ({})", i18n::t("msg.unknown_cmd", app.lang()), cmd),
            });
        }
    }
    false
}

pub(crate) fn open_command_palette(app: &mut App) {
    app.reload_skill_registry_from_disk();
    let lang = app.lang().to_string();
    let skill_commands = skill_command_items(&app.skill_registry);
    app.overlays.picker = Some(Picker {
        title: i18n::t("picker.command_palette", &lang).to_string(),
        selected: 0,
        scroll: 0,
        filter: String::new(),
        action: PickerAction::RunCommand,
        items: command_palette_items(
            "",
            &lang,
            &app.command_recents,
            &app.command_favorites,
            &skill_commands,
        ),
    });
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
