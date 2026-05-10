//! Slash command `/breakdown` - turn a Lean PRD into a structured task list.
//!
//! Reads `.code-cli/prds/<slug>.md`, calls the assistant in a HiddenSubmit turn
//! to produce `.code-cli/plans/<slug>-tasks.md`, with each task carrying its
//! intent, acceptance criteria, and `Affected modules` populated from the RAG
//! Graph. The command's last user-facing line is a strong nudge to run `/plan`.
//!
//! Also exposes [`auto_chain_section`] so `/prd`'s own prompt can embed the
//! same breakdown contract and chain seamlessly when the PRD reaches PASSED.

use crate::actions::reject_if_background_running;
use crate::*;

const PROMPT_TEMPLATE: &str = include_str!("prompts/breakdown.md");
const PRD_TO_BREAKDOWN_CHAIN: &str = include_str!("prompts/prd_to_breakdown_chain.md");

const HELP: &str = "Usage:\n  \
                    /breakdown                                  - pick the most-recent PRD\n  \
                    /breakdown <slug | path-to-prd.md>          - explicit PRD\n  \
                    /breakdown help                             - show this help\n\
                    \n\
                    Reads a Lean PRD and writes a task breakdown to \
                    .code-cli/plans/<slug>-tasks.md. Each task carries an intent, \
                    acceptance criteria, and Affected modules grounded in the \
                    RAG Graph. Ends with a /plan suggestion for the user.";

const GRAPH_BUDGET_CHARS: usize = 4000;
const GRAPH_CODE_FLOOR: usize = 1500;
const PRD_EXCERPT_CHARS: usize = 4000;

pub(super) fn cmd_breakdown(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        return;
    }
    let arg = arg.trim();
    if matches!(arg, "help" | "--help" | "-h" | "?") {
        app.push_system_msg(HELP.to_string());
        return;
    }

    let prd_rel = match resolve_prd_target(&app.cwd, arg) {
        Ok(rel) => rel,
        Err(reason) => {
            app.push_system_msg(reason);
            return;
        }
    };

    let prd_full = resolve_relative_path(&app.cwd, &prd_rel);
    if !prd_full.exists() {
        app.push_system_msg(format!("PRD not found: {prd_rel}"));
        return;
    }

    let plan_rel = plan_path_for(&prd_rel);
    let prd_excerpt = read_excerpt(&prd_full, PRD_EXCERPT_CHARS).unwrap_or_default();
    let graph_context = collect_graph_context(app, &prd_excerpt);
    let graph_status = if graph_context.is_some() {
        "graph context attached"
    } else {
        "no graph match"
    };

    let prompt = build_prompt(&prd_rel, &plan_rel, &prd_excerpt, graph_context.as_deref());
    let display = format!("/breakdown: {prd_rel} -> {plan_rel}");

    app.push_system_msg(format!(
        "/breakdown: {prd_rel} -> {plan_rel} ({graph_status})."
    ));
    app.pending_action = Some(PendingAction::HiddenSubmit { prompt, display });
}

/// Reusable prompt block embedded into `/prd`'s PASSED transition so the same
/// turn produces the task breakdown without a second user round-trip.
///
/// Template lives in `prompts/prd_to_breakdown_chain.md`; this helper just
/// substitutes the two paths and returns a fully-resolved string.
pub(super) fn auto_chain_section(prd_rel: &str, plan_rel: &str) -> String {
    PRD_TO_BREAKDOWN_CHAIN
        .replace("<<prd_rel>>", prd_rel)
        .replace("<<plan_rel>>", plan_rel)
}

fn collect_graph_context(app: &App, idea: &str) -> Option<String> {
    let graph = app.engine.graph.try_get_ready()?;
    let kw = graph.extract_keywords(idea);
    if kw.is_empty() {
        return None;
    }
    let raw = graph.format_for_prompt(&kw, GRAPH_BUDGET_CHARS, GRAPH_CODE_FLOOR, true);
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn resolve_prd_target(cwd: &str, arg: &str) -> Result<String, String> {
    if arg.is_empty() {
        return latest_prd_rel(cwd).ok_or_else(|| {
            "No PRD found in .code-cli/prds/. Run /prd <idea> first or pass a path.".to_string()
        });
    }
    Ok(normalize_prd_arg(arg))
}

fn normalize_prd_arg(arg: &str) -> String {
    let trimmed = arg
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .replace('\\', "/");
    if trimmed.ends_with(".md") || trimmed.contains('/') {
        trimmed
    } else {
        format!(".code-cli/prds/{trimmed}.md")
    }
}

fn latest_prd_rel(cwd: &str) -> Option<String> {
    let dir = if cwd.is_empty() {
        std::path::PathBuf::from(".code-cli/prds")
    } else {
        std::path::Path::new(cwd).join(".code-cli/prds")
    };
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut newest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        if newest.as_ref().is_none_or(|(t, _)| mtime > *t) {
            newest = Some((mtime, path));
        }
    }
    let path = newest?.1;
    let name = path.file_name()?.to_str()?.to_string();
    Some(format!(".code-cli/prds/{name}"))
}

fn plan_path_for(prd_rel: &str) -> String {
    let stem = std::path::Path::new(prd_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("plan");
    format!(".code-cli/plans/{stem}-tasks.md")
}

fn resolve_relative_path(cwd: &str, rel: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(rel);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if cwd.is_empty() {
        path.to_path_buf()
    } else {
        std::path::Path::new(cwd).join(path)
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("\n\n[truncated]");
    out
}

fn read_excerpt(path: &std::path::Path, max_chars: usize) -> Option<String> {
    Some(truncate_chars(
        &std::fs::read_to_string(path).ok()?,
        max_chars,
    ))
}

fn build_prompt(
    prd_rel: &str,
    plan_rel: &str,
    prd_excerpt: &str,
    graph_context: Option<&str>,
) -> String {
    let graph_block = build_graph_block(graph_context);

    PROMPT_TEMPLATE
        .replace("<<prd_rel>>", prd_rel)
        .replace("<<plan_rel>>", plan_rel)
        .replace("<<prd_excerpt>>", prd_excerpt)
        .replace("<<graph_block>>", &graph_block)
}

fn build_graph_block(graph_context: Option<&str>) -> String {
    match graph_context {
        Some(ctx) => format!(
            "\n[Affected Modules - codebase grounding from RAG Graph]\nUse these files/symbols when populating each task's `Affected modules`. Do not invent symbols outside this list.\n{ctx}\n"
        ),
        None => "\n[Affected Modules]\nGraph not ready or no symbol match. Mark each task's `Affected modules` as `[?]`.\n".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir_for(label: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "code-cli-breakdown-{}-{}-{}",
            label,
            std::process::id(),
            nanos
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalize_prd_arg_expands_bare_slug() {
        assert_eq!(normalize_prd_arg("billing"), ".code-cli/prds/billing.md");
    }

    #[test]
    fn normalize_prd_arg_keeps_path_input() {
        assert_eq!(
            normalize_prd_arg(".code-cli/prds/auth.md"),
            ".code-cli/prds/auth.md"
        );
    }

    #[test]
    fn normalize_prd_arg_translates_windows_separator() {
        assert_eq!(
            normalize_prd_arg(".code-cli\\prds\\auth.md"),
            ".code-cli/prds/auth.md"
        );
    }

    #[test]
    fn plan_path_swaps_dir_and_appends_tasks_suffix() {
        assert_eq!(
            plan_path_for(".code-cli/prds/billing.md"),
            ".code-cli/plans/billing-tasks.md"
        );
    }

    #[test]
    fn latest_prd_rel_returns_none_when_dir_missing() {
        let dir = temp_dir_for("missing");
        assert!(latest_prd_rel(dir.to_str().unwrap()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn latest_prd_rel_picks_newest_md_file() {
        let dir = temp_dir_for("newest");
        let prds = dir.join(".code-cli/prds");
        std::fs::create_dir_all(&prds).unwrap();
        std::fs::write(prds.join("old.md"), "old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(prds.join("new.md"), "new").unwrap();
        let latest = latest_prd_rel(dir.to_str().unwrap()).unwrap();
        assert_eq!(latest, ".code-cli/prds/new.md");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn latest_prd_rel_ignores_non_md_files() {
        let dir = temp_dir_for("ignore-non-md");
        let prds = dir.join(".code-cli/prds");
        std::fs::create_dir_all(&prds).unwrap();
        std::fs::write(prds.join("notes.txt"), "x").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(prds.join("real.md"), "y").unwrap();
        let latest = latest_prd_rel(dir.to_str().unwrap()).unwrap();
        assert_eq!(latest, ".code-cli/prds/real.md");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_prompt_attaches_graph_block_when_provided() {
        let p = build_prompt(
            ".code-cli/prds/billing.md",
            ".code-cli/plans/billing-tasks.md",
            "## Scope\n- Add billing",
            Some("\n[Graph Context]\nfn billing_charge"),
        );
        assert!(p.contains("Affected Modules - codebase grounding"));
        assert!(p.contains("billing_charge"));
        assert!(!p.contains("Graph not ready"));
    }

    #[test]
    fn build_prompt_marks_unknown_when_no_graph_context() {
        let p = build_prompt(
            ".code-cli/prds/x.md",
            ".code-cli/plans/x-tasks.md",
            "## Scope\n- thing",
            None,
        );
        assert!(p.contains("Graph not ready or no symbol match"));
        assert!(p.contains("`[?]`"));
    }

    #[test]
    fn build_prompt_caps_task_count_and_demands_observable_acceptance() {
        let p = build_prompt(
            ".code-cli/prds/x.md",
            ".code-cli/plans/x-tasks.md",
            "## Scope\n- thing",
            None,
        );
        assert!(p.contains("3-8 tasks"));
        assert!(p.contains("observable"));
        assert!(p.contains("never invent symbols"));
    }

    #[test]
    fn build_prompt_ends_with_run_plan_suggestion() {
        let p = build_prompt(
            ".code-cli/prds/x.md",
            ".code-cli/plans/x-tasks.md",
            "snippet",
            None,
        );
        assert!(p.contains("Run `/plan` to execute"));
    }

    #[test]
    fn auto_chain_section_instructs_same_turn_continuation() {
        let s = auto_chain_section(".code-cli/prds/x.md", ".code-cli/plans/x-tasks.md");
        assert!(s.contains("AUTO-CHAIN INTO BREAKDOWN"));
        assert!(s.contains("IMMEDIATELY in the SAME turn"));
        assert!(s.contains("Run `/plan` to execute"));
        assert!(s.contains("Do NOT ask the user whether to proceed"));
    }

    #[test]
    fn auto_chain_section_carries_task_format_template() {
        let s = auto_chain_section(".code-cli/prds/x.md", ".code-cli/plans/x-tasks.md");
        assert!(s.contains("TASK BREAKDOWN FORMAT"));
        assert!(s.contains("status: READY"));
        assert!(s.contains("Affected modules"));
        assert!(s.contains("Depends on"));
    }

    #[test]
    fn resolve_prd_target_returns_error_when_no_arg_and_no_prds() {
        let dir = temp_dir_for("empty");
        let result = resolve_prd_target(dir.to_str().unwrap(), "");
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_prd_target_normalizes_arg_when_provided() {
        let dir = temp_dir_for("normalize");
        let result = resolve_prd_target(dir.to_str().unwrap(), "billing").unwrap();
        assert_eq!(result, ".code-cli/prds/billing.md");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn help_text_mentions_plans_dir_and_plan_suggestion() {
        assert!(HELP.contains(".code-cli/plans/"));
        assert!(HELP.contains("/plan"));
    }

    #[test]
    fn build_prompt_substitutes_every_placeholder_in_template() {
        let p = build_prompt(
            ".code-cli/prds/billing.md",
            ".code-cli/plans/billing-tasks.md",
            "## Scope\n- Add billing",
            Some("\n[Graph]\nfn billing_charge"),
        );
        assert!(
            !p.contains("<<"),
            "unsubstituted placeholder leaked into prompt: {p}"
        );
    }

    #[test]
    fn auto_chain_section_substitutes_every_placeholder_in_template() {
        let s = auto_chain_section(".code-cli/prds/x.md", ".code-cli/plans/x-tasks.md");
        assert!(
            !s.contains("<<"),
            "unsubstituted placeholder leaked into chain: {s}"
        );
    }
}
