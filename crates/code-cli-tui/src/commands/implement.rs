//! `/implement` — kick off implementation of a task from a `/breakdown`
//! plan file.
//!
//! Reads `.code-cli/plans/<slug>-tasks.md`, picks one task (the first one
//! when no id given, or the explicit `<id>`), and queues an `AliasSubmit`
//! turn that prompts the assistant to implement it. Sub-task ↔ commit ↔
//! PR linking is deferred to R-005 sub-task 5-C — this command's only
//! responsibility is "translate task spec into a model-facing prompt".

use std::path::{Path, PathBuf};

use super::status::{extract_task_block, parse_tasks, resolve_plan_path};
use crate::actions::reject_if_background_running;
use crate::*;

pub(super) fn cmd_implement(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        return;
    }
    let arg = arg.trim();
    if arg.is_empty() || matches!(arg, "help" | "--help" | "-h" | "?") {
        app.push_system_msg(i18n::t("msg.implement.usage", app.lang()).to_string());
        return;
    }
    let (slug_or_path, task_id) = parse_implement_args(arg);
    let cwd = PathBuf::from(&app.cwd);
    let path = match resolve_plan_path(&cwd, &slug_or_path) {
        Ok(p) => p,
        Err(reason) => {
            app.push_system_msg(reason);
            return;
        }
    };
    let Ok(contents) = std::fs::read_to_string(&path) else {
        app.push_system_msg(format!(
            "Could not read plan file: {}",
            display_relative(&cwd, &path)
        ));
        return;
    };

    let chosen = match task_id.as_deref() {
        Some(id) => match extract_task_block(&contents, id) {
            Some(block) => (id.to_string(), block),
            None => {
                app.push_system_msg(format!(
                    "Task {id} not found in {}",
                    display_relative(&cwd, &path)
                ));
                return;
            }
        },
        None => {
            let tasks = parse_tasks(&contents);
            let Some(first) = tasks.first() else {
                app.push_system_msg(format!(
                    "No tasks parsed from {}",
                    display_relative(&cwd, &path)
                ));
                return;
            };
            let block = extract_task_block(&contents, &first.id).unwrap_or_default();
            (first.id.clone(), block)
        }
    };
    let (task_id, task_block) = chosen;

    let plan_label = display_relative(&cwd, &path);
    app.push_system_msg(
        i18n::t("msg.implement.starting", app.lang())
            .replace("{task_id}", &task_id)
            .replace("{plan}", &plan_label),
    );
    let prompt = build_implement_prompt(&plan_label, &task_block);
    app.pending_action = Some(PendingAction::AliasSubmit(prompt));
}

/// Split the `/implement` argument into `(slug_or_path, optional task id)`.
/// Whitespace-separated; only two tokens are honoured. Examples:
///
/// - `billing` → (`billing`, `None`)
/// - `billing T2` → (`billing`, `Some("T2")`)
/// - `docs/custom-tasks.md T3` → (`docs/custom-tasks.md`, `Some("T3")`)
pub(crate) fn parse_implement_args(arg: &str) -> (String, Option<String>) {
    let mut parts = arg.split_whitespace();
    let slug = parts.next().unwrap_or("").to_string();
    let id = parts.next().map(str::to_string);
    (slug, id)
}

fn build_implement_prompt(plan_label: &str, task_block: &str) -> String {
    format!(
        "Implement the task below from {plan_label}.\n\n\
         === TASK ===\n\
         {task_block}\n\
         === END TASK ===\n\n\
         Rules:\n\
         - Satisfy every acceptance criterion above. Do not stop early.\n\
         - Touch only the listed Affected modules unless absolutely necessary.\n\
         - Do not refactor beyond what the task requires; do not add features the task does not request.\n\
         - When done, summarise what changed and which acceptance criteria are now observably met."
    )
}

fn display_relative(cwd: &Path, path: &Path) -> String {
    path.strip_prefix(cwd)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_implement_args_returns_slug_and_no_task_id_for_one_token() {
        let (slug, id) = parse_implement_args("billing");
        assert_eq!(slug, "billing");
        assert_eq!(id, None);
    }

    #[test]
    fn parse_implement_args_returns_slug_and_task_id_for_two_tokens() {
        let (slug, id) = parse_implement_args("billing T2");
        assert_eq!(slug, "billing");
        assert_eq!(id.as_deref(), Some("T2"));
    }

    #[test]
    fn parse_implement_args_handles_path_argument() {
        let (slug, id) = parse_implement_args("docs/custom-tasks.md T3");
        assert_eq!(slug, "docs/custom-tasks.md");
        assert_eq!(id.as_deref(), Some("T3"));
    }

    #[test]
    fn parse_implement_args_ignores_extra_tokens() {
        // Only the first two tokens are honoured; everything after is dropped
        // so callers cannot accidentally smuggle prompt text via /implement.
        let (slug, id) = parse_implement_args("billing T2 some stray words");
        assert_eq!(slug, "billing");
        assert_eq!(id.as_deref(), Some("T2"));
    }

    #[test]
    fn parse_implement_args_returns_empty_slug_for_empty_input() {
        let (slug, id) = parse_implement_args("");
        assert!(slug.is_empty());
        assert_eq!(id, None);
    }

    #[test]
    fn build_implement_prompt_embeds_task_block_and_rules() {
        let block = "### T1. Demo\n- Intent: do X\n- Acceptance:\n  - x works\n";
        let prompt = build_implement_prompt(".code-cli/plans/demo-tasks.md", block);

        assert!(prompt.contains(".code-cli/plans/demo-tasks.md"));
        assert!(prompt.contains("### T1. Demo"));
        assert!(prompt.contains("- Acceptance:"));
        assert!(prompt.contains("  - x works"));
        assert!(prompt.contains("Satisfy every acceptance criterion"));
        assert!(prompt.contains("Touch only the listed Affected modules"));
    }
}
