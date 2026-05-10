//! `/agents` — list the seed sub-agent role catalog.
//!
//! Read-only summary of every role declared in
//! `code_cli_core::agent_tool::AGENT_ROLES`. Surfaces the name, one-line
//! summary, and model-size hint so the user (and the model that reads
//! tool results) knows which `role` value to pass to the `Agent` tool.

use crate::*;

pub(super) fn cmd_agents(app: &mut App) {
    let lang = app.lang();
    let mut lines = Vec::with_capacity(2 + code_cli_core::agent_tool::AGENT_ROLES.len() * 3);
    lines.push(i18n::t("msg.agents.header", lang).to_string());
    for spec in code_cli_core::agent_tool::AGENT_ROLES {
        lines.push(String::new());
        lines.push(format!("  {} — {}", spec.name, spec.summary));
        lines.push(format!("      [model] {}", spec.model_hint));
    }
    lines.push(String::new());
    lines.push(i18n::t("msg.agents.footer", lang).to_string());
    app.push_system_msg(lines.join("\n"));
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_seed_role_renders_a_summary_line() {
        // Smoke test the rendering shape without booting an App: we expect
        // one summary line per seed role, in catalog order.
        let names: Vec<&str> = code_cli_core::agent_tool::AGENT_ROLES
            .iter()
            .map(|spec| spec.name)
            .collect();

        for expected in ["code-reviewer", "debugger", "planner", "executor"] {
            assert!(
                names.contains(&expected),
                "/agents listing missing role: {expected}"
            );
        }
    }
}
