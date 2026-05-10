//! `/status` — show task breakdown progress for one or all PRDs.
//!
//! Reads `.code-cli/plans/<slug>-tasks.md` files (produced by `/breakdown`)
//! and renders a quick summary so the user knows what work is queued and
//! how many acceptance criteria each task has. With no argument, lists
//! every plan file. With `<slug>`, prints task-level detail for that plan.

use std::path::{Path, PathBuf};

use crate::*;

const PLANS_DIR: &str = ".code-cli/plans";
const TASK_SUFFIX: &str = "-tasks.md";

pub(super) fn cmd_status(app: &mut App, arg: &str) {
    let cwd = app.cwd.clone();
    let arg = arg.trim();
    let body = if arg.is_empty() {
        render_overview(Path::new(&cwd))
    } else {
        render_detail(Path::new(&cwd), arg)
    };
    app.push_system_msg(body);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskHeader {
    pub id: String,
    pub title: String,
    pub acceptance_count: usize,
}

fn render_overview(cwd: &Path) -> String {
    let plans_dir = cwd.join(PLANS_DIR);
    if !plans_dir.exists() {
        return format!(
            "No plans directory yet: {}",
            display_relative(cwd, &plans_dir)
        );
    }
    let entries = collect_plan_files(&plans_dir);
    if entries.is_empty() {
        return format!(
            "No task plans yet under {}",
            display_relative(cwd, &plans_dir)
        );
    }
    let mut lines = vec![format!("Plans ({}):", entries.len())];
    for path in &entries {
        let slug = slug_from_plan_path(path);
        let count = std::fs::read_to_string(path)
            .map(|c| parse_tasks(&c).len())
            .unwrap_or(0);
        let plural = if count == 1 { "" } else { "s" };
        lines.push(format!("  {slug} ({count} task{plural})"));
    }
    lines.push(String::new());
    lines.push("Use `/status <slug>` for task-level detail.".to_string());
    lines.join("\n")
}

fn render_detail(cwd: &Path, slug_or_path: &str) -> String {
    let path = match resolve_plan_path(cwd, slug_or_path) {
        Ok(p) => p,
        Err(reason) => return reason,
    };
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return format!("Could not read plan file: {}", display_relative(cwd, &path));
    };
    let tasks = parse_tasks(&contents);
    if tasks.is_empty() {
        return format!("No tasks parsed from {}", display_relative(cwd, &path));
    }
    let mut lines = vec![format!(
        "{} ({} tasks)",
        display_relative(cwd, &path),
        tasks.len()
    )];
    for task in &tasks {
        let plural = if task.acceptance_count == 1 { "" } else { "s" };
        lines.push(format!(
            "  {} {} — {} acceptance criteri{}",
            task.id,
            task.title,
            task.acceptance_count,
            if plural.is_empty() { "on" } else { "a" }
        ));
    }
    lines.join("\n")
}

fn collect_plan_files(plans_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(plans_dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.ends_with(TASK_SUFFIX))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Resolve a `/status` or `/implement` argument to an absolute file path
/// while rejecting input that would escape the workspace.
///
/// - **Bare slug** (e.g. `billing`): must be ASCII alphanumeric + `-`/`_`.
///   Resolves to `<cwd>/.code-cli/plans/<slug>-tasks.md`. Rejecting other
///   characters blocks `../etc/passwd`, NUL bytes, and weird Unicode that
///   could otherwise confuse path normalization.
/// - **Path-like** (contains `/` or `\`, or ends with `.md`): must not
///   contain a `..` traversal segment. Resolves under `cwd` so the user
///   can point at `docs/custom-tasks.md` etc. without permitting an
///   absolute escape (`/etc/passwd`) or relative escape (`../../foo`).
///
/// Returns `Err(message)` ready to surface to the user.
pub(crate) fn resolve_plan_path(cwd: &Path, slug_or_path: &str) -> Result<PathBuf, String> {
    if slug_or_path.is_empty() {
        return Err("Empty slug or path".to_string());
    }
    let path_like =
        slug_or_path.contains('/') || slug_or_path.contains('\\') || slug_or_path.ends_with(".md");
    if path_like {
        // Cross-platform absolute-path guard. `Path::is_absolute()` on
        // Windows does NOT treat `/etc/...` as absolute (Windows uses
        // drive letters), so we add explicit leading-separator checks so
        // `/etc/passwd.md` is rejected on every host.
        if slug_or_path.starts_with('/')
            || slug_or_path.starts_with('\\')
            || Path::new(slug_or_path).is_absolute()
        {
            return Err(format!("Absolute paths are not allowed: {slug_or_path}"));
        }
        if slug_or_path.split(['/', '\\']).any(|seg| seg == "..") {
            return Err(format!(
                "Path contains '..' traversal segment: {slug_or_path}"
            ));
        }
        Ok(cwd.join(slug_or_path))
    } else {
        if !slug_or_path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "Slug must be ASCII alphanumeric, '-', or '_': {slug_or_path}"
            ));
        }
        Ok(cwd
            .join(PLANS_DIR)
            .join(format!("{slug_or_path}{TASK_SUFFIX}")))
    }
}

/// Extract the full markdown body of a single task from a `/breakdown`-
/// shaped file. Returns the substring from the matching `### T<id>.`
/// header through (and including) the last line before the next `###` or
/// `##` heading. Returns `None` when the id is absent.
///
/// Skips ``` ``` ``` fenced blocks for header detection so a sample
/// `### T1.` quoted inside example markdown does not start or stop a
/// capture. Once capture is open, fenced lines INSIDE the task block are
/// included verbatim — only the header-detection toggle is fence-aware.
pub(crate) fn extract_task_block(contents: &str, task_id: &str) -> Option<String> {
    let target_id = task_id.trim();
    if target_id.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut capturing = false;
    let mut in_fence = false;
    for line in contents.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            if capturing {
                out.push_str(line);
                out.push('\n');
            }
            continue;
        }
        let is_section_heading =
            !in_fence && (trimmed.starts_with("### ") || trimmed.starts_with("## "));
        if is_section_heading {
            if capturing {
                // Hit the next section — stop before consuming it.
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("### ")
                && let Some((id, _)) = rest.split_once('.')
                && id.trim() == target_id
            {
                capturing = true;
            }
        }
        if capturing {
            out.push_str(line);
            out.push('\n');
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn slug_from_plan_path(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.trim_end_matches(TASK_SUFFIX).to_string())
        .unwrap_or_else(|| path.display().to_string())
}

fn display_relative(cwd: &Path, path: &Path) -> String {
    path.strip_prefix(cwd)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

/// Parse a `/breakdown`-shaped task file. Looks for `### T<n>. <title>`
/// headers and counts the two-space-indented bullets that follow each
/// header (which the breakdown template uses exclusively for acceptance
/// criteria — every other field is a single-line top-level dash).
///
/// Skips ``` ``` ``` fenced blocks so a sample `### T1.` quoted inside
/// example markdown does not get parsed as a real task header.
pub(crate) fn parse_tasks(contents: &str) -> Vec<TaskHeader> {
    let mut tasks: Vec<TaskHeader> = Vec::new();
    let mut in_fence = false;
    for line in contents.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("### ")
            && let Some((id, title)) = rest.split_once('.')
        {
            let id = id.trim();
            if is_task_id(id) {
                tasks.push(TaskHeader {
                    id: id.to_string(),
                    title: title.trim().to_string(),
                    acceptance_count: 0,
                });
            }
            continue;
        }
        if line.starts_with("  - ")
            && let Some(last) = tasks.last_mut()
        {
            last.acceptance_count += 1;
        }
    }
    tasks
}

fn is_task_id(s: &str) -> bool {
    s.len() > 1 && s.starts_with('T') && s[1..].chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    // `concat!` (rather than backslash line continuation) so the leading
    // two-space indent on each acceptance bullet is preserved verbatim;
    // the parser uses that indent to distinguish acceptance bullets from
    // the top-level `- Intent:` / `- Affected modules:` / `- Depends on:`
    // fields.
    const SAMPLE: &str = concat!(
        "---\n",
        "status: READY\n",
        "---\n",
        "\n",
        "# Task Breakdown: Demo\n",
        "\n",
        "## Tasks\n",
        "\n",
        "### T1. Add login form\n",
        "- Intent: build the form\n",
        "- Acceptance:\n",
        "  - submit calls /login\n",
        "  - error toast on 401\n",
        "- Affected modules: auth.rs\n",
        "- Depends on: none\n",
        "\n",
        "### T2. Wire session cookie\n",
        "- Intent: set session\n",
        "- Acceptance:\n",
        "  - cookie is HttpOnly\n",
        "- Affected modules: session.rs\n",
        "\n",
        "### Notes (not a task)\n",
        "Some text.\n",
    );

    #[test]
    fn parse_tasks_picks_up_t_headers_only() {
        let tasks = parse_tasks(SAMPLE);
        let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["T1", "T2"]);
    }

    #[test]
    fn parse_tasks_counts_indented_acceptance_bullets_only() {
        let tasks = parse_tasks(SAMPLE);
        assert_eq!(tasks[0].acceptance_count, 2);
        assert_eq!(tasks[1].acceptance_count, 1);
    }

    #[test]
    fn parse_tasks_keeps_titles_after_period() {
        let tasks = parse_tasks(SAMPLE);
        assert_eq!(tasks[0].title, "Add login form");
        assert_eq!(tasks[1].title, "Wire session cookie");
    }

    #[test]
    fn parse_tasks_returns_empty_for_unrelated_markdown() {
        let other = "# Some doc\n## Section\nbody text\n";
        assert!(parse_tasks(other).is_empty());
    }

    #[test]
    fn is_task_id_accepts_t_prefixed_digits_only() {
        assert!(is_task_id("T1"));
        assert!(is_task_id("T42"));
        assert!(!is_task_id("T"));
        assert!(!is_task_id("Task1"));
        assert!(!is_task_id("S1"));
        assert!(!is_task_id("T1a"));
    }

    #[test]
    fn slug_from_plan_path_strips_tasks_suffix() {
        assert_eq!(
            slug_from_plan_path(&PathBuf::from(".code-cli/plans/billing-tasks.md")),
            "billing"
        );
    }

    #[test]
    fn resolve_plan_path_treats_bare_slug_as_plans_dir_lookup() {
        let cwd = PathBuf::from("/work");
        assert_eq!(
            resolve_plan_path(&cwd, "billing").unwrap(),
            PathBuf::from("/work/.code-cli/plans/billing-tasks.md")
        );
    }

    #[test]
    fn resolve_plan_path_treats_path_like_argument_as_relative_path() {
        let cwd = PathBuf::from("/work");
        assert_eq!(
            resolve_plan_path(&cwd, "docs/custom-tasks.md").unwrap(),
            PathBuf::from("/work/docs/custom-tasks.md")
        );
    }

    #[test]
    fn resolve_plan_path_rejects_traversal_segments() {
        let cwd = PathBuf::from("/work");
        let err = resolve_plan_path(&cwd, "../../etc/passwd").expect_err("'..' should be rejected");
        assert!(err.contains("traversal"), "got: {err}");

        let err = resolve_plan_path(&cwd, "docs/../../etc/passwd")
            .expect_err("nested '..' should be rejected");
        assert!(err.contains("traversal"), "got: {err}");
    }

    #[test]
    fn resolve_plan_path_rejects_absolute_paths() {
        let cwd = PathBuf::from("/work");
        let err = resolve_plan_path(&cwd, "/etc/passwd.md")
            .expect_err("absolute paths should be rejected");
        assert!(err.contains("Absolute"), "got: {err}");
    }

    #[test]
    fn resolve_plan_path_rejects_non_alphanumeric_slug() {
        let cwd = PathBuf::from("/work");
        let err =
            resolve_plan_path(&cwd, "billing.secret").expect_err("dotted slug should be rejected");
        assert!(err.contains("alphanumeric"), "got: {err}");

        let err =
            resolve_plan_path(&cwd, "billing!").expect_err("special chars should be rejected");
        assert!(err.contains("alphanumeric"), "got: {err}");
    }

    #[test]
    fn resolve_plan_path_rejects_empty_input() {
        let cwd = PathBuf::from("/work");
        assert!(resolve_plan_path(&cwd, "").is_err());
    }

    #[test]
    fn resolve_plan_path_accepts_alphanumeric_dash_underscore_slugs() {
        let cwd = PathBuf::from("/work");
        for ok in ["billing", "auth-rewrite", "pen_edit_modes", "T1_2024"] {
            assert!(
                resolve_plan_path(&cwd, ok).is_ok(),
                "expected '{ok}' to be accepted"
            );
        }
    }

    #[test]
    fn extract_task_block_returns_full_section_through_next_heading() {
        let block = extract_task_block(SAMPLE, "T1").expect("T1 should be present");

        assert!(block.contains("### T1. Add login form"));
        assert!(block.contains("- Intent: build the form"));
        assert!(block.contains("- Acceptance:"));
        assert!(block.contains("  - submit calls /login"));
        assert!(block.contains("  - error toast on 401"));
        assert!(block.contains("- Affected modules: auth.rs"));
        assert!(block.contains("- Depends on: none"));
        // Stops before T2's header.
        assert!(!block.contains("### T2."));
        assert!(!block.contains("Wire session cookie"));
    }

    #[test]
    fn extract_task_block_stops_before_unrelated_section() {
        // T2 sits between T1 and the "### Notes" non-task section. Make
        // sure the Notes block does not bleed into T2's output.
        let block = extract_task_block(SAMPLE, "T2").expect("T2 should be present");

        assert!(block.contains("### T2. Wire session cookie"));
        assert!(block.contains("  - cookie is HttpOnly"));
        assert!(!block.contains("### Notes"));
        assert!(!block.contains("Some text."));
    }

    #[test]
    fn extract_task_block_returns_none_for_missing_id() {
        assert!(extract_task_block(SAMPLE, "T9").is_none());
        assert!(extract_task_block(SAMPLE, "").is_none());
    }

    /// `### T1.` quoted inside a fenced code block must not be treated as a
    /// real task header. Without fence tracking the parser would either
    /// mis-count tasks or stop capture early at a phantom heading.
    #[test]
    fn parse_tasks_ignores_t_headers_inside_fenced_code_blocks() {
        let with_fence = concat!(
            "## Tasks\n",
            "\n",
            "### T1. Real task\n",
            "- Intent: do real work\n",
            "- Acceptance:\n",
            "  - real bullet\n",
            "\n",
            "Some prose. Below is a sample to inline:\n",
            "\n",
            "```markdown\n",
            "### T7. Sample-only task (should NOT be parsed)\n",
            "- Intent: documentation example\n",
            "  - example bullet (should NOT count toward T1)\n",
            "```\n",
            "\n",
            "### T2. Real follow-up\n",
            "- Intent: more work\n",
            "- Acceptance:\n",
            "  - second real bullet\n",
        );

        let tasks = parse_tasks(with_fence);
        let ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();

        assert_eq!(ids, vec!["T1", "T2"], "T7 inside fence must not be parsed");
        assert_eq!(
            tasks[0].acceptance_count, 1,
            "T1 should not absorb fenced bullet"
        );
        assert_eq!(tasks[1].acceptance_count, 1);
    }

    #[test]
    fn extract_task_block_does_not_stop_at_fenced_heading() {
        // Capture open on T1; T2 sits behind a fenced sample of `### T9.`.
        // Without fence tracking, the parser would stop capture at the
        // phantom T9 header.
        let with_fence = concat!(
            "### T1. Real task\n",
            "- Intent: do real work\n",
            "\n",
            "Sample only:\n",
            "```\n",
            "### T9. Phantom heading\n",
            "```\n",
            "- Acceptance:\n",
            "  - real bullet\n",
            "\n",
            "### T2. Next task\n",
        );
        let block = extract_task_block(with_fence, "T1").expect("T1 present");

        assert!(block.contains("### T1. Real task"));
        assert!(
            block.contains("### T9. Phantom heading"),
            "fenced sample stays inside T1's body"
        );
        assert!(block.contains("real bullet"));
        // Stops before T2.
        assert!(!block.contains("### T2."));
    }
}
