//! Slash commands — approval policy (approve) and cost summary.

use crate::*;

pub(super) fn cmd_approve(app: &mut App, arg: &str) {
    let mode = parse_permission_mode(arg);
    if let Some(m) = mode {
        apply_approval_policy(app, m);
    } else if arg.eq_ignore_ascii_case("auto") {
        app.push_system_msg(if app.lang() == "ko" {
            "`auto`는 자율주행 모드입니다. 승인 정책은 `/approve bypass`, `/approve accept-edits`, `/approve default`, `/approve plan` 중 하나를 사용하세요."
                .to_string()
        } else {
            "`auto` is autonomous mode. For approval policy, use `/approve bypass`, `/approve accept-edits`, `/approve default`, or `/approve plan`."
                .to_string()
        });
    } else {
        open_approve_picker(app);
    }
}

pub(super) fn cmd_plan(app: &mut App, arg: &str) {
    if crate::actions::reject_if_background_running(app) {
        app.consensus_workflow = None;
        app.consensus_status = None;
        return;
    }
    let (review_mode, task) = parse_plan_args(arg);
    if task.is_empty() {
        // `/plan` always means "ralplan-style consensus planning". Mode
        // toggling lives in `/approve plan` (or Shift+Tab) so this command
        // has one purpose only — show usage when the task is missing.
        app.push_system_msg(i18n::t("msg.plan.usage", app.lang()).to_string());
        return;
    }
    let perspectives = plan_perspectives();
    let tasks: Vec<String> = perspectives
        .iter()
        .map(|perspective| build_plan_prompt(&task, perspective))
        .collect();
    let display_names = plan_display_names();
    let review_suffix = if review_mode {
        " (review mode — synthesis paused for approval)"
    } else {
        ""
    };
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "\u{25B6} Plan stage 1/3: collecting plans{}\nTask: {}\nAgents: {} read-only perspectives",
            review_suffix,
            task,
            tasks.len()
        ),
    });
    app.set_turn_notice(
        ActivityStatus::Running,
        "Planning with read-only agents",
        "Collecting distinct plans before synthesis",
        None,
    );
    app.start_consensus_status(ConsensusKind::Plan, &task, tasks.len());
    app.consensus_workflow = Some(ConsensusWorkflow::Plan(task));
    app.consensus_review_mode = review_mode;
    app.pending_consensus_synthesis = None;
    app.pending_action = Some(PendingAction::Swarm {
        tasks,
        config: consensus_swarm_config(display_names),
    });
}

/// Parse `/plan` args into (review_mode, task). Recognises `--review` as
/// either the leading or trailing token; the rest of the input becomes the
/// task verbatim. Examples:
///
/// - `/plan fix the parser` -> (false, "fix the parser")
/// - `/plan --review fix the parser` -> (true, "fix the parser")
/// - `/plan fix the parser --review` -> (true, "fix the parser")
fn parse_plan_args(arg: &str) -> (bool, String) {
    let trimmed = arg.trim();
    let mut review = false;
    let stripped = trimmed
        .strip_prefix("--review")
        .map(|rest| {
            review = true;
            rest.trim_start()
        })
        .unwrap_or(trimmed);
    let stripped = stripped
        .strip_suffix("--review")
        .map(|rest| {
            review = true;
            rest.trim_end()
        })
        .unwrap_or(stripped);
    (review, stripped.trim().to_string())
}

/// `/run` — submit the synthesis prompt that was queued by a `/plan
/// --review` consensus run. No-op (with an explanatory message) when no
/// synthesis is waiting, so `/run` cannot accidentally re-run a previous
/// turn.
pub(super) fn cmd_run(app: &mut App) {
    if crate::actions::reject_if_background_running(app) {
        return;
    }
    let Some(synthesis) = app.pending_consensus_synthesis.take() else {
        app.push_system_msg(i18n::t("msg.run.no_pending", app.lang()).to_string());
        return;
    };
    // Drop the saved task too — once the synthesis runs, /replan against
    // the same task no longer makes sense (the user accepted this plan).
    app.pending_consensus_task = None;
    app.push_system_msg(i18n::t("msg.run.executing", app.lang()).to_string());
    app.pending_action = Some(PendingAction::AliasSubmit(synthesis));
}

/// `/cancel-plan` — discard a queued `/plan --review` synthesis without
/// running it. Leaves the rendered consensus messages in place so the user
/// still has the read-only plan output for reference.
pub(super) fn cmd_cancel_plan(app: &mut App) {
    let had_pending = app.pending_consensus_synthesis.take().is_some();
    app.pending_consensus_task = None;
    if !had_pending {
        app.push_system_msg(i18n::t("msg.cancel_plan.no_pending", app.lang()).to_string());
        return;
    }
    app.push_system_msg(i18n::t("msg.cancel_plan.discarded", app.lang()).to_string());
}

/// `/replan <feedback>` — discard the queued synthesis and re-run
/// `/plan --review` with the original task plus the user's feedback,
/// closing the approval-cancellation-feedback loop. No-op (with an
/// explanatory message) when no plan is waiting or when the feedback is
/// empty so the command cannot silently start a fresh consensus.
pub(super) fn cmd_replan(app: &mut App, arg: &str) {
    if crate::actions::reject_if_background_running(app) {
        return;
    }
    let feedback = arg.trim();
    if feedback.is_empty() {
        app.push_system_msg(i18n::t("msg.replan.usage", app.lang()).to_string());
        return;
    }
    let Some(task) = app.pending_consensus_task.take() else {
        app.push_system_msg(i18n::t("msg.replan.no_pending", app.lang()).to_string());
        return;
    };
    // Drop the now-stale synthesis; the rebuilt /plan call will produce a
    // fresh one from the combined task.
    app.pending_consensus_synthesis = None;
    let combined = build_replan_task(&task, feedback);
    app.push_system_msg(
        i18n::t("msg.replan.restarting", app.lang()).replace("{feedback}", feedback),
    );
    cmd_plan(app, &format!("--review {combined}"));
}

fn build_replan_task(original: &str, feedback: &str) -> String {
    format!("{original}\n\nUser feedback after first plan: {feedback}")
}

fn plan_perspectives() -> [&'static str; 3] {
    [
        "Correctness and edge cases: identify verification steps and likely failure modes.",
        "Smallest viable implementation: minimize diff size and avoid unnecessary abstraction.",
        "Risk and rollback: identify what is reversible, what needs user confirmation, and what tests prove safety.",
    ]
}

fn plan_display_names() -> Vec<String> {
    [
        "Correctness and edge cases",
        "Smallest viable implementation",
        "Risk and rollback",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn build_plan_prompt(task: &str, perspective: &str) -> String {
    format!(
        "You are a read-only planning sub-agent. Draft a concise numbered plan (up to 6 steps) for the task below.\n\
         Perspective: {perspective}\n\
         DO NOT execute commands and DO NOT modify files. Output the plan only. If the request is vague, state your interpretation explicitly at the top.\n\n\
         Task: {task}"
    )
}

fn consensus_swarm_config(task_display_names: Vec<String>) -> code_cli_core::swarm::SwarmConfig {
    code_cli_core::swarm::SwarmConfig {
        read_only: true,
        permission_mode_override: Some(code_cli_tools::PermissionMode::Plan),
        task_display_names,
        ..Default::default()
    }
}

fn parse_permission_mode(arg: &str) -> Option<code_cli_tools::PermissionMode> {
    match arg {
        "bypass" | "on" | "trust-all" | "all" => Some(code_cli_tools::PermissionMode::Bypass),
        "default" | "off" | "ask" => Some(code_cli_tools::PermissionMode::Default),
        "accept-edits" | "acceptEdits" | "edits" => {
            Some(code_cli_tools::PermissionMode::AcceptEdits)
        }
        "plan" => Some(code_cli_tools::PermissionMode::Plan),
        _ => None,
    }
}

pub(crate) fn apply_approval_policy(app: &mut App, mode: code_cli_tools::PermissionMode) {
    let snapshot = if let Ok(mut ctx) = app.engine.tool_ctx.try_write() {
        ctx.permission_mode = mode;
        Some(ctx.clone())
    } else {
        None
    };
    if let (Some(cron), Some(snapshot)) = (&app.cron, snapshot) {
        cron.update_tool_context(snapshot);
    }
    app.push_system_msg(approval_policy_message(app.lang(), mode));
}

pub(crate) fn cycle_approval_policy(app: &mut App) {
    let cycled = if let Ok(mut ctx) = app.engine.tool_ctx.try_write() {
        ctx.permission_mode = ctx.permission_mode.next();
        Some((ctx.permission_mode, ctx.clone()))
    } else {
        None
    };
    let Some((mode, snapshot)) = cycled else {
        return;
    };
    if let Some(cron) = &app.cron {
        cron.update_tool_context(snapshot);
    }
    let label = approval_policy_short_label(app.lang(), mode);
    let header = approval_policy_title(app.lang());
    app.toast = Some(crate::Toast::new(
        format!("{header}: {label}"),
        std::time::Duration::from_secs(2),
    ));
    if mode == code_cli_tools::PermissionMode::Plan {
        crate::open_plan_pipeline_setup(app);
    } else if is_plan_pipeline_picker(app) {
        app.overlays.picker = None;
    }
    if mode != code_cli_tools::PermissionMode::Plan {
        crate::restore_plan_pipeline_runtime(app);
    }
}

fn is_plan_pipeline_picker(app: &App) -> bool {
    app.overlays.picker.as_ref().is_some_and(|picker| {
        matches!(
            picker.action,
            PickerAction::PlanPipelineMenu
                | PickerAction::PlanPipelineDesignProvider
                | PickerAction::PlanPipelineDesignModel
                | PickerAction::PlanPipelineDevelopmentProvider
                | PickerAction::PlanPipelineDevelopmentModel
        )
    })
}

pub(crate) fn approval_policy_message(lang: &str, mode: code_cli_tools::PermissionMode) -> String {
    format!(
        "\u{2713} {}: {}",
        approval_policy_title(lang),
        approval_policy_detail(lang, mode)
    )
}

pub(crate) fn approval_policy_title(lang: &str) -> &'static str {
    if lang == "ko" {
        "승인 정책"
    } else {
        "Approval policy"
    }
}

pub(crate) fn approval_policy_short_label(
    lang: &str,
    mode: code_cli_tools::PermissionMode,
) -> &'static str {
    match (lang, mode) {
        ("ko", code_cli_tools::PermissionMode::Bypass) => "전체 신뢰",
        ("ko", code_cli_tools::PermissionMode::AcceptEdits) => "파일 편집 허용",
        ("ko", code_cli_tools::PermissionMode::Default) => "기본 확인",
        ("ko", code_cli_tools::PermissionMode::Plan) => "읽기 전용",
        (_, code_cli_tools::PermissionMode::Bypass) => "Trust all",
        (_, code_cli_tools::PermissionMode::AcceptEdits) => "Allow file edits",
        (_, code_cli_tools::PermissionMode::Default) => "Ask first",
        (_, code_cli_tools::PermissionMode::Plan) => "Read-only",
    }
}

fn approval_policy_detail(lang: &str, mode: code_cli_tools::PermissionMode) -> &'static str {
    match (lang, mode) {
        ("ko", code_cli_tools::PermissionMode::Bypass) => {
            "전체 신뢰 - 모든 도구 실행을 확인 없이 허용합니다."
        }
        ("ko", code_cli_tools::PermissionMode::AcceptEdits) => {
            "파일 편집 허용 - Write/Edit은 허용하고 Bash/위험 작업은 확인합니다."
        }
        ("ko", code_cli_tools::PermissionMode::Default) => {
            "기본 확인 - 파일 변경과 쓰기 도구 실행 전에 확인합니다."
        }
        ("ko", code_cli_tools::PermissionMode::Plan) => {
            "읽기 전용 - 변경 작업을 막고 분석/계획만 허용합니다."
        }
        (_, code_cli_tools::PermissionMode::Bypass) => {
            "Trust all - allow every tool action without prompting."
        }
        (_, code_cli_tools::PermissionMode::AcceptEdits) => {
            "Allow file edits - Write/Edit can run, Bash and risky actions still ask."
        }
        (_, code_cli_tools::PermissionMode::Default) => {
            "Ask first - confirm file changes and write-capable tools."
        }
        (_, code_cli_tools::PermissionMode::Plan) => {
            "Read-only - block mutations and allow analysis/planning only."
        }
    }
}

fn open_approve_picker(app: &mut App) {
    let current = app
        .engine
        .tool_ctx
        .try_read()
        .map(|ctx| ctx.permission_mode)
        .unwrap_or(code_cli_tools::PermissionMode::Default);
    let lang = app.lang().to_string();
    let modes = [
        (
            "bypass",
            approval_picker_label(&lang, code_cli_tools::PermissionMode::Bypass),
        ),
        (
            "accept-edits",
            approval_picker_label(&lang, code_cli_tools::PermissionMode::AcceptEdits),
        ),
        (
            "default",
            approval_picker_label(&lang, code_cli_tools::PermissionMode::Default),
        ),
        (
            "plan",
            approval_picker_label(&lang, code_cli_tools::PermissionMode::Plan),
        ),
    ];
    let selected = modes
        .iter()
        .position(|(v, _)| *v == current.as_str())
        .unwrap_or(0);
    app.overlays.picker = Some(Picker {
        title: approval_policy_title(app.lang()).to_string(),
        scroll: 0,
        filter: String::new(),
        items: modes
            .iter()
            .map(|(value, label)| PickerItem {
                label: label.to_string(),
                value: value.to_string(),
                hint: if *value == current.as_str() {
                    "\u{25CF} active".to_string()
                } else {
                    String::new()
                },
                is_separator: false,
            })
            .collect(),
        selected,
        action: PickerAction::ChangeApproval,
    });
}

fn approval_picker_label(lang: &str, mode: code_cli_tools::PermissionMode) -> &'static str {
    match (lang, mode) {
        ("ko", code_cli_tools::PermissionMode::Bypass) => "전체 신뢰 - 모든 도구 확인 없이 허용",
        ("ko", code_cli_tools::PermissionMode::AcceptEdits) => {
            "파일 편집 허용 - Bash/위험 작업은 확인"
        }
        ("ko", code_cli_tools::PermissionMode::Default) => "기본 확인 - 쓰기/실행 전에 확인",
        ("ko", code_cli_tools::PermissionMode::Plan) => "읽기 전용 - 변경 금지",
        (_, code_cli_tools::PermissionMode::Bypass) => {
            "Trust all - allow every tool without prompts"
        }
        (_, code_cli_tools::PermissionMode::AcceptEdits) => {
            "Allow file edits - ask for Bash/risky actions"
        }
        (_, code_cli_tools::PermissionMode::Default) => "Ask first - confirm writes/execution",
        (_, code_cli_tools::PermissionMode::Plan) => "Read-only - block changes",
    }
}

pub(super) fn cmd_cost(app: &mut App) {
    let total = app.total_input_tokens + app.total_output_tokens;
    let model = if app.engine.model.is_empty() {
        "(unknown)"
    } else {
        app.engine.model.as_str()
    };
    let cost_line = if app.estimated_cost > 0.0 {
        format!(
            "  {}:   {} ({})",
            i18n::t("msg.cost", app.lang()),
            code_cli_core::cost::format_cost(app.estimated_cost),
            model,
        )
    } else if total > 0 {
        // Tokens were consumed but the model has no known pricing
        // (e.g. custom provider). Show a placeholder rather than $0.00.
        format!("  {}:   — ({})", i18n::t("msg.cost", app.lang()), model,)
    } else {
        String::new()
    };
    let mut content = format!(
        "{}:\n  {}: {} in / {} out\n  {}:  {}",
        i18n::t("msg.token_usage", app.lang()),
        i18n::t("msg.tokens", app.lang()),
        format_thousands(app.total_input_tokens),
        format_thousands(app.total_output_tokens),
        i18n::t("msg.total", app.lang()),
        format_thousands(total),
    );
    if !cost_line.is_empty() {
        content.push('\n');
        content.push_str(&cost_line);
    }
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content,
    });
}

/// Format a non-negative integer with comma thousands separators (en-US style).
fn format_thousands(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    let len = bytes.len();
    for (i, b) in bytes.iter().enumerate() {
        let from_end = len - i;
        if i > 0 && from_end.is_multiple_of(3) {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_thousands_basic() {
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_thousands(42), "42");
        assert_eq!(format_thousands(1_000), "1,000");
        assert_eq!(format_thousands(12_345), "12,345");
        assert_eq!(format_thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn plan_perspectives_are_distinct() {
        let perspectives = plan_perspectives();

        assert_eq!(perspectives.len(), 3);
        assert_ne!(perspectives[0], perspectives[1]);
        assert_ne!(perspectives[1], perspectives[2]);
    }

    #[test]
    fn build_plan_prompt_is_read_only_and_includes_perspective() {
        let prompt = build_plan_prompt("fix parser", "Correctness");

        assert!(prompt.contains("Correctness"));
        assert!(prompt.contains("fix parser"));
        assert!(prompt.contains("DO NOT execute commands"));
        assert!(prompt.contains("DO NOT modify files"));
    }

    #[test]
    fn parse_plan_args_default_returns_no_review() {
        let (review, task) = parse_plan_args("fix the parser");
        assert!(!review);
        assert_eq!(task, "fix the parser");
    }

    #[test]
    fn parse_plan_args_recognises_leading_review_flag() {
        let (review, task) = parse_plan_args("--review fix the parser");
        assert!(review);
        assert_eq!(task, "fix the parser");
    }

    #[test]
    fn parse_plan_args_recognises_trailing_review_flag() {
        let (review, task) = parse_plan_args("fix the parser --review");
        assert!(review);
        assert_eq!(task, "fix the parser");
    }

    #[test]
    fn parse_plan_args_handles_review_only_input() {
        let (review, task) = parse_plan_args("--review");
        assert!(review);
        assert!(task.is_empty());
    }

    #[test]
    fn parse_plan_args_strips_surrounding_whitespace() {
        let (review, task) = parse_plan_args("   --review   add tests   ");
        assert!(review);
        assert_eq!(task, "add tests");
    }

    #[test]
    fn build_replan_task_keeps_original_and_appends_feedback() {
        let combined = build_replan_task("fix the parser", "use ast traversal");

        assert!(combined.contains("fix the parser"));
        assert!(combined.contains("use ast traversal"));
        assert!(
            combined.find("use ast traversal").unwrap() > combined.find("fix the parser").unwrap(),
            "feedback should follow the original task"
        );
    }

    #[test]
    fn build_replan_task_round_trips_through_parse_plan_args() {
        // /replan rebuilds a `--review <combined>` arg and feeds it back
        // into parse_plan_args. That round-trip must yield review=true and
        // preserve every byte of the combined task (including the embedded
        // newline) so the next consensus runs on the same text.
        let combined = build_replan_task("draft the spec", "more error cases");
        let arg = format!("--review {combined}");
        let (review, task) = parse_plan_args(&arg);

        assert!(review);
        assert_eq!(task, combined);
    }

    #[test]
    fn consensus_swarm_config_forces_read_only_plan_mode() {
        let config = consensus_swarm_config(plan_display_names());

        assert!(config.read_only);
        assert_eq!(
            config.permission_mode_override,
            Some(code_cli_tools::PermissionMode::Plan)
        );
        assert_eq!(
            config.task_display_names,
            vec![
                "Correctness and edge cases".to_string(),
                "Smallest viable implementation".to_string(),
                "Risk and rollback".to_string(),
            ]
        );
    }

    #[test]
    fn approve_auto_is_not_permission_mode_alias() {
        assert_eq!(parse_permission_mode("auto"), None);
        assert_eq!(
            parse_permission_mode("bypass"),
            Some(code_cli_tools::PermissionMode::Bypass)
        );
    }

    #[test]
    fn approval_policy_message_does_not_use_auto_word_for_bypass() {
        let message = approval_policy_message("en", code_cli_tools::PermissionMode::Bypass);

        assert!(message.contains("Approval policy"));
        assert!(message.contains("Trust all"));
        assert!(!message.to_ascii_lowercase().contains("auto"));
    }
}
