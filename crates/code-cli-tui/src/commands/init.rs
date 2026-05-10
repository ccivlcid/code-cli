//! Slash command `/init` - analyze this repo and write a fresh AGENTS.md.
//!
//! This command asks the model to inspect the current repository and create or update
//! AGENTS.md using the project's real commands, layout, and conventions.
//!
//! Usage:
//!   /init                  - create or refresh AGENTS.md
//!   /init guide            - show first-run guidance without editing files
//!   /init force            - overwrite AGENTS.md without a backup
//!   /init append           - append new sections to AGENTS.md
//!   /init --help           - show usage
use crate::*;

const HELP: &str = "Usage:\n  \
                    /init          - analyze the repo and write AGENTS.md\n  \
                    /init guide    - show first-run guidance without editing files\n  \
                    /init force    - overwrite existing AGENTS.md without backup\n  \
                    /init append   - append new sections to existing AGENTS.md";

#[derive(Debug, PartialEq, Eq)]
enum InitMode {
    Default,
    Force,
    Append,
}

pub(super) fn cmd_init(app: &mut App, arg: &str) {
    let mode = match arg.trim() {
        "" => InitMode::Default,
        "guide" | "status" | "doctor" => {
            app.push_system_msg(build_onboarding_guide(app));
            return;
        }
        "force" | "--force" | "-f" => InitMode::Force,
        "append" | "--append" => InitMode::Append,
        "help" | "--help" | "-h" | "?" => {
            app.push_system_msg(HELP.to_string());
            return;
        }
        other => {
            app.push_system_msg(format!("Unknown /init option '{}'\n\n{}", other, HELP));
            return;
        }
    };

    let cwd_label = display_cwd(&app.cwd);
    let agents_md_exists = std::path::Path::new(&app.cwd).join("AGENTS.md").exists();
    let prompt = build_prompt(&cwd_label, &mode, agents_md_exists);
    let display = build_display_prompt(&cwd_label, &mode, agents_md_exists);

    app.push_system_msg(format!(
        "/init: analyzing project at {} and writing AGENTS.md ({}).",
        cwd_label,
        mode_label(&mode)
    ));
    app.pending_action = Some(PendingAction::HiddenSubmit { prompt, display });
}

fn mode_label(mode: &InitMode) -> &'static str {
    match mode {
        InitMode::Default => "default",
        InitMode::Force => "force overwrite",
        InitMode::Append => "append",
    }
}

fn display_cwd(raw: &str) -> String {
    if raw.is_empty() {
        ".".to_string()
    } else {
        raw.to_string()
    }
}

fn build_display_prompt(cwd: &str, mode: &InitMode, agents_md_exists: bool) -> String {
    let target_state = if agents_md_exists {
        "refresh AGENTS.md"
    } else {
        "create AGENTS.md"
    };
    format!(
        "/init: {} in {}\nMode: {}",
        target_state,
        cwd,
        mode_label(mode)
    )
}

const PROMPT_TEMPLATE: &str = include_str!("prompts/init.md");

fn build_prompt(cwd: &str, mode: &InitMode, agents_md_exists: bool) -> String {
    let mode_block = mode_block_for(mode, agents_md_exists);
    PROMPT_TEMPLATE
        .replace("<<cwd>>", cwd)
        .replace("<<mode_block>>", mode_block)
}

fn mode_block_for(mode: &InitMode, agents_md_exists: bool) -> &'static str {
    match (mode, agents_md_exists) {
        (InitMode::Force, _) => {
            "MODE: force overwrite.\n\
             - If `AGENTS.md` exists at the repo root, REPLACE it entirely.\n\
             - Do NOT create any backup file (.bak, .old, etc.).\n"
        }
        (InitMode::Append, true) => {
            "MODE: append.\n\
             - Read the existing `AGENTS.md` first to understand what is already there.\n\
             - Append a new dated section at the END of the file rather than rewriting.\n\
             - Use a heading like `## Updated <YYYY-MM-DD>` and only add NEW information that is missing from the existing content. Do not duplicate sections.\n"
        }
        (InitMode::Append, false) => {
            "MODE: append (no existing file).\n\
             - `AGENTS.md` does not exist yet. Create it from scratch as a fresh document.\n"
        }
        (InitMode::Default, true) => {
            "MODE: refresh.\n\
             - `AGENTS.md` already exists. Read it first to keep any project-specific conventions/wording the team explicitly chose.\n\
             - Then rewrite the file as a single coherent document, preserving the team's voice and any IMPORTANT/MUST/NEVER directives, while updating outdated commands, file paths, and structure descriptions.\n"
        }
        (InitMode::Default, false) => {
            "MODE: fresh.\n\
             - No `AGENTS.md` exists yet at the repo root. Create one from scratch.\n"
        }
    }
}

fn build_onboarding_guide(app: &App) -> String {
    let model = if app.engine.model.is_empty() {
        "default"
    } else {
        &app.engine.model
    };
    let permission_mode = app
        .engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode.as_str().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let runtime_note = match app.provider_mode.as_str() {
        "api" => "code-cli owns native tools, permissions, hooks, and MCP.",
        "cli" => "External CLI owns its internal tool loop; code-cli preflights edits.",
        _ => "Provider runtime is configured outside the standard api/cli values.",
    };

    format!(
        "code-cli first-run guide\n\
         \n\
         Project: {cwd}\n\
         Provider: {provider}\n\
         Model: {model}\n\
         Runtime: {runtime}\n\
         Permission: {permission}\n\
         \n\
         {runtime_note}\n\
         \n\
         Recommended first task:\n\
           이 프로젝트 구조를 요약해줘. 파일은 수정하지 마.\n\
         \n\
         Safe next steps:\n\
           /changes      inspect file changes\n\
           /checkpoints  list edit groups by turn\n\
           /undo-turn    revert the latest turn's edits\n\
           /approve      review approval policy\n\
           /provider     review provider configuration\n\
         \n\
         To generate or refresh AGENTS.md, run /init.",
        cwd = display_cwd(&app.cwd),
        provider = &app.provider_name,
        model = model,
        runtime = &app.provider_mode,
        permission = permission_mode,
        runtime_note = runtime_note
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_prompt_force_mode_says_overwrite() {
        let p = build_prompt("/repo", &InitMode::Force, true);
        assert!(p.contains("force overwrite"));
        assert!(p.contains("REPLACE"));
        assert!(p.contains("/repo"));
    }

    #[test]
    fn build_prompt_append_mode_with_existing_file_keeps_content() {
        let p = build_prompt("/repo", &InitMode::Append, true);
        assert!(p.contains("Append a new dated section"));
        assert!(!p.contains("Create it from scratch"));
    }

    #[test]
    fn build_prompt_append_mode_without_file_creates_fresh() {
        let p = build_prompt("/repo", &InitMode::Append, false);
        assert!(p.contains("does not exist yet"));
    }

    #[test]
    fn build_display_prompt_stays_short_and_hides_internal_instructions() {
        let display = build_display_prompt("/repo", &InitMode::Default, true);
        assert!(display.contains("/init: refresh AGENTS.md"));
        assert!(display.contains("Mode: default"));
        assert!(!display.contains("INVESTIGATION"));
        assert!(!display.contains("OUTPUT REQUIREMENTS"));
        assert!(display.len() < 120);
    }

    #[test]
    fn build_prompt_default_mode_handles_existing_file_as_refresh() {
        let p = build_prompt("/repo", &InitMode::Default, true);
        assert!(p.contains("MODE: refresh"));
        assert!(p.contains("preserving the team's"));
    }

    #[test]
    fn build_prompt_default_mode_creates_when_missing() {
        let p = build_prompt("/repo", &InitMode::Default, false);
        assert!(p.contains("MODE: fresh"));
        assert!(p.contains("Create one from scratch"));
    }

    #[test]
    fn mode_label_returns_human_readable_strings() {
        assert_eq!(mode_label(&InitMode::Default), "default");
        assert_eq!(mode_label(&InitMode::Force), "force overwrite");
        assert_eq!(mode_label(&InitMode::Append), "append");
    }

    #[test]
    fn display_cwd_falls_back_to_dot() {
        assert_eq!(display_cwd(""), ".");
        assert_eq!(display_cwd("/repo"), "/repo");
    }

    #[test]
    fn help_mentions_first_run_guide() {
        assert!(HELP.contains("/init guide"));
    }

    #[test]
    fn build_prompt_substitutes_every_placeholder_in_template() {
        for mode in [InitMode::Default, InitMode::Force, InitMode::Append] {
            for exists in [true, false] {
                let p = build_prompt("/repo", &mode, exists);
                assert!(
                    !p.contains("<<"),
                    "unsubstituted placeholder leaked into prompt (mode={:?}, exists={}): {}",
                    mode,
                    exists,
                    p
                );
            }
        }
    }
}
