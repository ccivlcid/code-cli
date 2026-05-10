//! Command palette item building and ranking.

use crate::{
    PickerItem,
    commands::{SLASH_COMMANDS, SlashCommandItem, command_item_matches},
    i18n,
};

pub(crate) fn command_palette_items(
    filter: &str,
    lang: &str,
    recents: &[String],
    favorites: &[String],
    skill_commands: &[SlashCommandItem],
) -> Vec<PickerItem> {
    let normalized = filter.trim().trim_start_matches('/').to_lowercase();
    let mut commands: Vec<SlashCommandItem> = SLASH_COMMANDS
        .iter()
        .map(|cmd| SlashCommandItem {
            name: cmd.name.to_string(),
            description: i18n::cmd_desc(&cmd.name[1..], lang).to_string(),
            requires_input: crate::commands::command_requires_input(cmd.name),
        })
        .collect();
    commands.extend_from_slice(skill_commands);
    let mut items = commands
        .iter()
        .enumerate()
        .filter(|(_, cmd)| command_item_matches(cmd, &normalized))
        .map(|(idx, cmd)| {
            let favorite_pos = favorites.iter().position(|item| item == &cmd.name);
            let recent_pos = recents.iter().position(|item| item == &cmd.name);
            (command_palette_rank(idx, favorite_pos, recent_pos), cmd)
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|(rank, _)| *rank);
    items
        .into_iter()
        .map(|(_, cmd)| PickerItem {
            label: cmd.name.clone(),
            value: cmd.name.clone(),
            hint: command_palette_hint(cmd, lang, recents, favorites),
            is_separator: false,
        })
        .collect()
}

pub(crate) fn command_palette_rank(
    index: usize,
    favorite_pos: Option<usize>,
    recent_pos: Option<usize>,
) -> usize {
    if let Some(pos) = favorite_pos {
        pos
    } else if let Some(pos) = recent_pos {
        100 + pos
    } else {
        1000 + index
    }
}

fn command_palette_hint(
    cmd: &SlashCommandItem,
    lang: &str,
    recents: &[String],
    favorites: &[String],
) -> String {
    let mut tags = Vec::new();
    if favorites.iter().any(|item| item == &cmd.name) {
        tags.push("fav");
    }
    if recents.iter().any(|item| item == &cmd.name) {
        tags.push("recent");
    }
    let desc = if cmd.description.starts_with("Skill") {
        cmd.description.as_str()
    } else {
        i18n::cmd_desc(&cmd.name[1..], lang)
    };
    if tags.is_empty() {
        desc.to_string()
    } else {
        format!("[{}] {}", tags.join(","), desc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_filters_by_description() {
        let items = command_palette_items("token usage", "en", &[], &[], &[]);

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, "/cost");
    }

    #[test]
    fn command_palette_prioritizes_favorites_and_recents() {
        let recents = vec!["/subagent".to_string()];
        let favorites = vec!["/resume".to_string()];

        let items = command_palette_items("", "en", &recents, &favorites, &[]);

        assert_eq!(items[0].value, "/resume");
        assert_eq!(items[1].value, "/subagent");
        assert!(items[0].hint.contains("fav"));
        assert!(items[1].hint.contains("recent"));
    }

    #[test]
    fn command_palette_includes_skill_commands() {
        let registry = registry_with_skill("audit", "Audit risky code");
        let skill_commands = crate::commands::skill_command_items(&registry);

        let items = command_palette_items("audit", "en", &[], &[], &skill_commands);

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].value, "/audit");
        assert_eq!(items[0].hint, "Skill: Audit risky code");
    }

    fn registry_with_skill(name: &str, description: &str) -> code_cli_core::skills::SkillRegistry {
        let dir = std::env::temp_dir().join(format!(
            "code-cli-palette-skill-test-{}-{}",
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
}
