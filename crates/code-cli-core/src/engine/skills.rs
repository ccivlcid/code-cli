//! Skill-catalog and active-skill management methods on [`super::Engine`].

use super::{Engine, helpers::active_skill_tool_whitelist};

impl Engine {
    /// Replace the set of active skill bodies. Each entry is `(name, body, tools)`.
    /// Empty slice clears the section. Triggers an immediate system-prompt
    /// rebuild so the next turn picks up the change.
    pub fn set_active_skills(&mut self, skills: &[(String, String, Vec<String>)]) {
        let allowed = active_skill_tool_whitelist(skills);
        if let Ok(mut ctx) = self.tool_ctx.try_write() {
            ctx.allowed_tools = allowed;
        }
        if skills.is_empty() {
            self.active_skills_section.clear();
        } else {
            let mut text = String::from(
                "\n\n# Active Skills\n\n\
                 These skills are currently active. Apply them whenever relevant.\n\n",
            );
            for (name, body, tools) in skills {
                text.push_str(&format!("## Skill: {}\n\n{}\n\n", name, body.trim()));
                if !tools.is_empty() {
                    text.push_str(&format!("Allowed tools: {}\n\n", tools.join(", ")));
                }
            }
            self.active_skills_section = text;
        }
        self.rebuild_system_prompt();
    }

    /// Publish the catalog of all *available* skills (name + one-line description)
    /// so the model can decide when to ask for one to be enabled. Inactive
    /// skills only contribute their `description`; their bodies stay hidden
    /// until explicitly enabled.
    pub fn set_skill_catalog(&mut self, catalog: &[(String, String)]) {
        if catalog.is_empty() {
            self.skill_catalog_section.clear();
        } else {
            let mut text = String::from(
                "\n\n# Skill Catalog\n\n\
                 The following skills are available. If a task aligns with one, \
                 mention it to the user and suggest `/skill enable <name>` rather \
                 than improvising.\n\
                 Do not invoke external Skill tools or Claude Code plugins for code-cli skills. \
                 code-cli skills are files under `.code-cli/skills/` or `~/.code-cli/skills/`.\n\n",
            );
            for (name, description) in catalog {
                let desc = if description.is_empty() {
                    "(no description)".to_string()
                } else {
                    description.clone()
                };
                text.push_str(&format!("- `{}` — {}\n", name, desc));
            }
            text.push('\n');
            self.skill_catalog_section = text;
        }
        self.rebuild_system_prompt();
    }
}
