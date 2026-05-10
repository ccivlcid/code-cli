//! `/ralph` — autonomous self-continuation until the task is complete.
//!
//! Ralph is intentionally different from a normal prompt. It gives the model a
//! durable mission and then automatically submits follow-up turns until the
//! assistant emits a standalone `DONE` sentinel, the user stops it, or the
//! safety iteration limit is reached.

use crate::actions::reject_if_background_running;
use crate::*;

const DEFAULT_MAX_ITERATIONS: u32 = 20;
const HARD_MAX_ITERATIONS: u32 = 100;

#[derive(Debug, Eq, PartialEq)]
enum RalphCommand {
    Start { task: String, max_iterations: u32 },
    Stop,
    Status,
    Usage,
}

pub(super) fn cmd_ralph(app: &mut App, arg: &str) {
    match parse_ralph_command(arg) {
        RalphCommand::Start {
            task,
            max_iterations,
        } => start_ralph(app, task, max_iterations),
        RalphCommand::Stop => stop_ralph(app),
        RalphCommand::Status => show_ralph_status(app),
        RalphCommand::Usage => {
            app.push_system_msg(i18n::t("msg.ralph.usage", app.lang()).to_string())
        }
    }
}

pub(super) fn cmd_auto(app: &mut App, arg: &str) {
    match parse_ralph_command(arg) {
        RalphCommand::Start {
            task,
            max_iterations,
        } => start_auto(app, task, max_iterations),
        RalphCommand::Stop => stop_auto(app),
        RalphCommand::Status => show_auto_status(app),
        RalphCommand::Usage => app.push_system_msg(auto_usage(app.lang()).to_string()),
    }
}

fn start_ralph(app: &mut App, task: String, max_iterations: u32) {
    if reject_if_background_running(app) {
        return;
    }
    if app.ralph_loop.is_some() {
        app.push_system_msg(
            "Ralph is already running. Use /ralph status or /ralph stop first.".to_string(),
        );
        return;
    }
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "\u{25B6} Ralph started: {} (max {} turns, Esc/Ctrl+C or /ralph stop to stop)",
            task, max_iterations
        ),
    });
    app.ralph_loop = Some(RalphLoopState {
        task: task.clone(),
        iteration: 1,
        max_iterations,
    });
    app.pending_action = Some(PendingAction::AliasSubmit(build_initial_prompt(
        &task,
        max_iterations,
    )));
}

fn start_auto(app: &mut App, task: String, max_iterations: u32) {
    if reject_if_background_running(app) {
        return;
    }
    if app.ralph_loop.is_some() {
        app.push_system_msg(auto_already_running(app.lang()).to_string());
        return;
    }
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: if app.lang() == "ko" {
            format!(
                "\u{25B6} 자율주행 모드 시작: {} (최대 {}턴, Esc/Ctrl+C 또는 /auto stop으로 중지)",
                task, max_iterations
            )
        } else {
            format!(
                "\u{25B6} Auto mode started: {} (max {} turns, Esc/Ctrl+C or /auto stop to stop)",
                task, max_iterations
            )
        },
    });
    app.ralph_loop = Some(RalphLoopState {
        task: task.clone(),
        iteration: 1,
        max_iterations,
    });
    app.pending_action = Some(PendingAction::AliasSubmit(build_initial_prompt(
        &task,
        max_iterations,
    )));
}

fn stop_ralph(app: &mut App) {
    if app.ralph_loop.take().is_some() {
        app.push_system_msg(i18n::t("msg.ralph.stopped", app.lang()).to_string());
    } else {
        app.push_system_msg("Ralph is not running.".to_string());
    }
}

fn stop_auto(app: &mut App) {
    if app.ralph_loop.take().is_some() {
        app.push_system_msg(if app.lang() == "ko" {
            "자율주행 모드를 중지했습니다.".to_string()
        } else {
            "Auto mode stopped.".to_string()
        });
    } else {
        app.push_system_msg(if app.lang() == "ko" {
            "자율주행 모드가 실행 중이 아닙니다.".to_string()
        } else {
            "Auto mode is not running.".to_string()
        });
    }
}

fn show_ralph_status(app: &mut App) {
    let Some(state) = &app.ralph_loop else {
        app.push_system_msg("Ralph is not running.".to_string());
        return;
    };
    app.push_system_msg(format!(
        "Ralph running: turn {}/{} — {}",
        state.iteration, state.max_iterations, state.task
    ));
}

fn show_auto_status(app: &mut App) {
    let Some(state) = &app.ralph_loop else {
        app.push_system_msg(if app.lang() == "ko" {
            "자율주행 모드가 실행 중이 아닙니다.".to_string()
        } else {
            "Auto mode is not running.".to_string()
        });
        return;
    };
    app.push_system_msg(if app.lang() == "ko" {
        format!(
            "자율주행 모드 실행 중: {}/{}턴 - {}",
            state.iteration, state.max_iterations, state.task
        )
    } else {
        format!(
            "Auto mode running: turn {}/{} - {}",
            state.iteration, state.max_iterations, state.task
        )
    });
}

fn auto_usage(lang: &str) -> &'static str {
    if lang == "ko" {
        "사용법: /auto <작업>\n       /auto status\n       /auto stop\n자율주행 모드는 DONE이 나올 때까지 여러 턴에 걸쳐 작업을 계속합니다."
    } else {
        "Usage: /auto <task>\n       /auto status\n       /auto stop\nAuto mode keeps working across turns until the assistant outputs DONE."
    }
}

fn auto_already_running(lang: &str) -> &'static str {
    if lang == "ko" {
        "자율주행 모드가 이미 실행 중입니다. /auto status 또는 /auto stop을 사용하세요."
    } else {
        "Auto mode is already running. Use /auto status or /auto stop first."
    }
}

fn parse_ralph_command(arg: &str) -> RalphCommand {
    let trimmed = arg.trim();
    if trimmed.is_empty() || matches!(trimmed, "help" | "--help" | "-h" | "?") {
        return RalphCommand::Usage;
    }
    if trimmed.eq_ignore_ascii_case("stop") || trimmed.eq_ignore_ascii_case("cancel") {
        return RalphCommand::Stop;
    }
    if trimmed.eq_ignore_ascii_case("status") {
        return RalphCommand::Status;
    }

    let mut max_iterations = DEFAULT_MAX_ITERATIONS;
    let mut task_parts = Vec::new();
    let mut tokens = trimmed.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        if let Some(value) = token.strip_prefix("--max=") {
            let Some(parsed) = parse_max_iterations(value) else {
                return RalphCommand::Usage;
            };
            max_iterations = parsed;
            continue;
        }
        if token == "--max" {
            let Some(value) = tokens.next() else {
                return RalphCommand::Usage;
            };
            let Some(parsed) = parse_max_iterations(value) else {
                return RalphCommand::Usage;
            };
            max_iterations = parsed;
            continue;
        }
        task_parts.push(token);
    }

    let task = task_parts.join(" ").trim().to_string();
    if task.is_empty() {
        return RalphCommand::Usage;
    }
    RalphCommand::Start {
        task,
        max_iterations,
    }
}

fn parse_max_iterations(value: &str) -> Option<u32> {
    let parsed = value.parse::<u32>().ok()?;
    if (1..=HARD_MAX_ITERATIONS).contains(&parsed) {
        Some(parsed)
    } else {
        None
    }
}

pub(crate) fn build_initial_prompt(task: &str, max_iterations: u32) -> String {
    format!(
        "[Ralph autonomous loop]\n\
         Mission: complete the task below, not merely discuss it.\n\n\
         Task:\n{task}\n\n\
         Operating rules:\n\
         1. Inspect the repository and make concrete progress each turn.\n\
         2. Use tools when needed. Prefer small, verifiable steps.\n\
         3. At the end of every turn, decide whether real work remains.\n\
         4. If work remains, briefly state the next step. Do not print DONE.\n\
         5. Only when the task is fully complete, output a final concise summary and then put DONE on its own final line.\n\
         6. Safety cap: this Ralph session has at most {max_iterations} assistant turns."
    )
}

pub(crate) fn build_continue_prompt(task: &str, iteration: u32, max_iterations: u32) -> String {
    format!(
        "[Ralph continuation {iteration}/{max_iterations}]\n\
         Continue the same mission. Do not restart from scratch.\n\n\
         Mission:\n{task}\n\n\
         If the mission is fully complete, provide a concise final summary and put DONE on its own final line. \
         If not complete, make the next concrete progress step now and do not print DONE."
    )
}

/// Detect Ralph's terminal sentinel.
///
/// `DONE` must be alone on its own line and outside fenced code blocks. This
/// avoids accidental completion when the model says "not done" or shows a code
/// snippet containing `DONE`.
pub(crate) fn response_indicates_done(text: &str) -> bool {
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && trimmed == "DONE" {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ralph_start_uses_default_max() {
        assert_eq!(
            parse_ralph_command("fix the parser"),
            RalphCommand::Start {
                task: "fix the parser".to_string(),
                max_iterations: DEFAULT_MAX_ITERATIONS,
            }
        );
    }

    #[test]
    fn parse_ralph_start_accepts_max_option() {
        assert_eq!(
            parse_ralph_command("--max 7 fix tests"),
            RalphCommand::Start {
                task: "fix tests".to_string(),
                max_iterations: 7,
            }
        );
        assert_eq!(
            parse_ralph_command("--max=3 ship it"),
            RalphCommand::Start {
                task: "ship it".to_string(),
                max_iterations: 3,
            }
        );
    }

    #[test]
    fn parse_ralph_rejects_bad_max() {
        assert_eq!(parse_ralph_command("--max 0 fix"), RalphCommand::Usage);
        assert_eq!(parse_ralph_command("--max 101 fix"), RalphCommand::Usage);
        assert_eq!(parse_ralph_command("--max nope fix"), RalphCommand::Usage);
    }

    #[test]
    fn response_done_requires_standalone_line_outside_code_fence() {
        assert!(response_indicates_done("Summary\nDONE"));
        assert!(!response_indicates_done("not DONE yet"));
        assert!(!response_indicates_done("```text\nDONE\n```"));
    }

    #[test]
    fn prompts_include_task_and_iteration_boundaries() {
        let initial = build_initial_prompt("fix bug", 9);
        assert!(initial.contains("fix bug"));
        assert!(initial.contains("9 assistant turns"));

        let next = build_continue_prompt("fix bug", 2, 9);
        assert!(next.contains("2/9"));
        assert!(next.contains("fix bug"));
    }
}
