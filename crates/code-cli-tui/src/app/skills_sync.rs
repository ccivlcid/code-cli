//! Skill registry reload and engine sync. Decides which skills to inject
//! into the engine's system prompt for the current turn.

use crate::App;

impl App {
    /// Reload skill files from disk and drop active entries that no longer
    /// exist. This keeps slash commands current when a turn creates a new
    /// `.code-cli/skills/<name>/SKILL.md` file while the TUI is already open.
    pub(crate) fn reload_skill_registry_from_disk(&mut self) {
        let cwd = std::path::PathBuf::from(&self.cwd);
        self.skill_registry = code_cli_core::skills::SkillRegistry::load(&cwd);
        let alive: std::collections::HashSet<String> = self
            .skill_registry
            .all()
            .map(|skill| skill.meta.name.clone())
            .collect();
        self.active_skills.retain(|name| alive.contains(name));
    }

    /// Snapshot of `(name, body, tools)` triples for currently active skills.
    fn collect_active_skill_bodies(&self) -> Vec<(String, String, Vec<String>)> {
        self.active_skills
            .iter()
            .filter_map(|name| {
                self.skill_registry
                    .get(name)
                    .map(|skill| (name.clone(), skill.body.clone(), skill.meta.tools.clone()))
            })
            .collect()
    }

    /// Push the current `active_skills` bodies and full catalog into the
    /// engine's system prompt. Call after enable/disable/reload so the next
    /// turn reflects the change.
    pub(crate) fn sync_skills_to_engine(&mut self) {
        let bodies = self.collect_active_skill_bodies();
        let catalog: Vec<(String, String)> = self
            .skill_registry
            .all()
            .map(|s| (s.meta.name.clone(), s.meta.description.clone()))
            .collect();
        self.engine.set_skill_catalog(&catalog);
        self.engine.set_active_skills(&bodies);
    }

    /// Re-sync skills before a user submit, including any whose triggers
    /// match the incoming `user_text`. Auto-matched skills are added on top of
    /// explicitly enabled ones for this single turn; the explicit `active_skills`
    /// set is not mutated.
    pub(crate) fn sync_skills_with_query(&mut self, user_text: &str) {
        self.sync_skills_with_query_and_extra(user_text, None);
    }

    /// Same as `sync_skills_with_query`, but includes one explicit skill for
    /// the current turn without mutating the persistent `active_skills` set.
    pub(crate) fn sync_skills_with_query_and_extra(
        &mut self,
        user_text: &str,
        extra_skill: Option<&str>,
    ) {
        self.reload_skill_registry_from_disk();
        let mut union = self.active_skills.clone();
        if let Some(name) = extra_skill {
            union.insert(name.to_string());
        }
        for skill in self.skill_registry.match_triggers(user_text) {
            union.insert(skill.meta.name.clone());
        }
        let bodies: Vec<(String, String, Vec<String>)> = union
            .into_iter()
            .filter_map(|name| {
                self.skill_registry
                    .get(&name)
                    .map(|skill| (name, skill.body.clone(), skill.meta.tools.clone()))
            })
            .collect();
        let catalog: Vec<(String, String)> = self
            .skill_registry
            .all()
            .map(|s| (s.meta.name.clone(), s.meta.description.clone()))
            .collect();
        self.engine.set_skill_catalog(&catalog);
        self.engine.set_active_skills(&bodies);
    }
}
