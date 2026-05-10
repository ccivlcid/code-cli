//! Unit tests for `commands/mod.rs` — separated to keep production file under 500 lines.

use super::*;

#[test]
fn command_match_accepts_name_without_slash() {
    let cmd = SLASH_COMMANDS
        .iter()
        .find(|cmd| cmd.name == "/resume")
        .unwrap();

    assert!(command_matches_for_test(cmd, "resume", "en"));
    assert!(command_matches_for_test(cmd, "/res", "en"));
}

#[test]
fn command_match_accepts_description_text() {
    let cmd = SLASH_COMMANDS
        .iter()
        .find(|cmd| cmd.name == "/sessions")
        .unwrap();

    assert!(command_matches_for_test(cmd, "saved", "en"));
}

#[test]
fn built_in_commands_are_not_alias_candidates() {
    assert!(!can_dispatch_alias("/clear"));
    assert!(!can_dispatch_alias("/provider"));
    assert!(!can_dispatch_alias("/quit"));
}

#[test]
fn unknown_commands_can_dispatch_aliases() {
    assert!(can_dispatch_alias("/test"));
    assert!(can_dispatch_alias("/build"));
}

#[test]
fn slash_command_items_include_registered_skills() {
    let registry = registry_with_skill("review-code", "Review the current change");

    let items = slash_command_items("en", &registry);

    let skill = items
        .iter()
        .find(|item| item.name == "/review-code")
        .unwrap();
    assert_eq!(skill.description, "Skill: Review the current change");
    assert!(!skill.requires_input);
}

#[test]
fn menu_ranking_puts_favorites_then_recents_then_remainder() {
    // Mirror `update_menu`'s ranking pipeline without needing a full App.
    // Favorites must surface first; recents follow in recents order; every
    // other command falls back to declaration order behind both.
    let registry = code_cli_core::skills::SkillRegistry::default();
    let items = slash_command_items("en", &registry);
    let favorites = ["/breakdown".to_string()];
    let recents = ["/agents".to_string(), "/status".to_string()];

    let mut ranked: Vec<(usize, &SlashCommandItem)> = items
        .iter()
        .enumerate()
        .map(|(idx, cmd)| {
            let f = favorites.iter().position(|i| i == &cmd.name);
            let r = recents.iter().position(|i| i == &cmd.name);
            (crate::command_palette::command_palette_rank(idx, f, r), cmd)
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    let names: Vec<&str> = ranked.iter().map(|(_, cmd)| cmd.name.as_str()).collect();

    // Favorite at position 0.
    assert_eq!(names[0], "/breakdown", "favorite should rank first");

    // Recents follow in recents-order.
    let agents_pos = names.iter().position(|n| *n == "/agents").unwrap();
    let status_pos = names.iter().position(|n| *n == "/status").unwrap();
    assert!(
        agents_pos < status_pos,
        "more-recent /agents should rank before /status"
    );

    // Both recents come before any non-recent command (e.g. /exit).
    let exit_pos = names.iter().position(|n| *n == "/exit").unwrap();
    assert!(agents_pos < exit_pos);
    assert!(status_pos < exit_pos);
}

#[test]
fn noisy_advanced_commands_are_hidden_from_default_palette() {
    let registry = code_cli_core::skills::SkillRegistry::default();
    let items = slash_command_items("en", &registry);
    let visible: std::collections::HashSet<_> =
        items.iter().map(|item| item.name.as_str()).collect();

    for hidden in [
        "/remember",
        "/forget",
        "/swarm-run",
        "/retry-subagents",
        "/cron",
        "/skill",
        "/hook",
        "/reindex",
        "/undo-turn",
        "/checkpoints",
        // /paste is dispatched by the user typing it explicitly but the
        // primary entry point is Ctrl+V (event/mod.rs::dispatch_key) — the
        // slash command would just clutter the palette.
        "/paste",
    ] {
        assert!(!visible.contains(hidden), "{hidden} should stay hidden");
        assert!(
            is_known_command(hidden),
            "{hidden} should remain dispatchable"
        );
    }

    assert!(visible.contains("/memory"));
    assert!(visible.contains("/ralph"));
}

#[test]
fn command_requires_input_only_for_unsafe_empty_dispatch() {
    assert!(command_requires_input("/init"));
    assert!(command_requires_input("/auto"));
    assert!(command_requires_input("/ralph"));
    assert!(command_requires_input("/swarm"));
    assert!(command_requires_input("/swarm-run"));
    assert!(!command_requires_input("/model"));
    assert!(!command_requires_input("/provider"));
    assert!(!command_requires_input("/cron"));
    assert!(!command_requires_input("/reindex"));
}

#[test]
fn built_in_command_copy_does_not_contain_question_mark_mojibake() {
    for command in SLASH_COMMANDS {
        let key = command.name.trim_start_matches('/');
        for lang in ["en", "ko"] {
            let desc = i18n::cmd_desc(key, lang);
            assert!(!desc.is_empty(), "{lang} description missing for {key}");
            assert!(
                !desc.contains("??"),
                "{lang} description for {key} looks corrupted: {desc}"
            );
        }
    }

    for key in [
        "picker.approve.bypass",
        "picker.approve.accept_edits",
        "picker.approve.default",
        "picker.approve.plan",
        "help.shortcut_perm_mode",
    ] {
        for lang in ["en", "ko"] {
            let text = i18n::t(key, lang);
            assert!(!text.is_empty(), "{lang} text missing for {key}");
            assert!(
                !text.contains("??"),
                "{lang} text for {key} looks corrupted: {text}"
            );
        }
    }
}

#[test]
fn approval_copy_uses_policy_not_auto_permission_mode() {
    assert_eq!(
        i18n::cmd_desc("approve", "en"),
        "Approval policy: bypass/accept-edits/default/plan"
    );
    assert_eq!(
        i18n::cmd_desc("auto", "en"),
        "Autonomous mode: /auto <task>"
    );

    let shortcut = i18n::t("help.shortcut_perm_mode", "en");
    assert!(shortcut.contains("approval policy"));
    assert!(!shortcut.contains("permission mode"));
    assert!(!shortcut.contains("auto-edit"));
}

fn registry_with_skill(name: &str, description: &str) -> code_cli_core::skills::SkillRegistry {
    let dir = std::env::temp_dir().join(format!(
        "code-cli-tui-skill-test-{}-{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.md")),
        format!("---\nname: {name}\ndescription: {description}\n---\nbody\n"),
    )
    .unwrap();
    let registry = code_cli_core::skills::SkillRegistry::load_paths(&[&dir]);
    let _ = std::fs::remove_dir_all(&dir);
    registry
}
