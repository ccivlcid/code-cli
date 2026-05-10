//! Slash command — concurrent sub-agent swarm.

use super::PendingAction;
use crate::actions::reject_if_background_running;
use crate::app::SwarmStatus;
use crate::*;

const MAX_SUBAGENT_COUNT: usize = 8;

pub(super) fn cmd_swarm(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        return;
    }
    if arg.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.swarm.usage", app.lang()).to_string(),
        });
        return;
    }
    let tasks = parse_swarm_tasks(arg);
    if tasks.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.swarm.no_tasks", app.lang()).to_string(),
        });
    } else {
        let run_command = swarm_run_command(&tasks);
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format_swarm_preview(app.lang(), &tasks, &run_command),
        });
        app.input_set(run_command);
        app.menu_visible = false;
    }
}

pub(super) fn cmd_swarm_run(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        return;
    }
    let tasks = parse_swarm_tasks(arg);
    if tasks.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.swarm.no_tasks", app.lang()).to_string(),
        });
    } else {
        start_swarm_tasks(app, tasks);
    }
}

pub(super) fn cmd_subagent(app: &mut App, arg: &str) {
    if reject_if_background_running(app) {
        return;
    }
    let request = match parse_subagent_request(arg) {
        Ok(request) => request,
        Err(SubagentParseError::MissingTask) => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: i18n::t("msg.swarm.usage_subagent", app.lang()).to_string(),
            });
            return;
        }
        Err(SubagentParseError::InvalidCount) => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: i18n::t("msg.swarm.invalid_subagent_count", app.lang()).to_string(),
            });
            return;
        }
    };
    let tasks = numbered_subagent_tasks(request.count, &request.task);
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "{} {} task(s)...",
            i18n::t("msg.swarm.starting_subagent", app.lang()),
            tasks.len()
        ),
    });
    app.pending_action = Some(PendingAction::Swarm {
        tasks,
        config: code_cli_core::swarm::SwarmConfig {
            max_concurrent: request.count,
            ..Default::default()
        },
    });
}

pub(super) fn cmd_retry_subagents(app: &mut App) {
    retry_failed_subagents(app);
}

pub(crate) fn retry_failed_subagents(app: &mut App) {
    if reject_if_background_running(app) {
        return;
    }
    let tasks = failed_swarm_tasks(app);
    if tasks.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.swarm.no_failed_retry", app.lang()).to_string(),
        });
        return;
    }
    start_retry_swarm_tasks(app, tasks);
}

fn start_swarm_tasks(app: &mut App, tasks: Vec<String>) {
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "{} {} task(s)... ({})",
            i18n::t("msg.swarm.starting", app.lang()),
            tasks.len(),
            i18n::t("msg.swarm.starting_note", app.lang()),
        ),
    });
    app.pending_action = Some(PendingAction::Swarm {
        tasks,
        config: code_cli_core::swarm::SwarmConfig::default(),
    });
}

fn start_retry_swarm_tasks(app: &mut App, tasks: Vec<String>) {
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "{} {} task(s)...",
            i18n::t("msg.swarm.retrying_failed", app.lang()),
            tasks.len()
        ),
    });
    app.pending_action = Some(PendingAction::Swarm {
        tasks,
        config: code_cli_core::swarm::SwarmConfig::default(),
    });
}

fn failed_swarm_tasks(app: &App) -> Vec<String> {
    failed_swarm_task_labels(app.swarm_status.as_ref())
}

fn parse_swarm_tasks(arg: &str) -> Vec<String> {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.contains(';') {
        return task_pieces(trimmed.split(';'));
    }
    if trimmed.lines().count() > 1 {
        return task_pieces(trimmed.lines());
    }
    task_pieces(std::iter::once(trimmed))
}

#[derive(Debug, Eq, PartialEq)]
struct SubagentRequest {
    count: usize,
    task: String,
}

#[derive(Debug, Eq, PartialEq)]
enum SubagentParseError {
    MissingTask,
    InvalidCount,
}

fn parse_subagent_request(arg: &str) -> Result<SubagentRequest, SubagentParseError> {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return Err(SubagentParseError::MissingTask);
    }

    let Some((first, rest)) = trimmed.split_once(char::is_whitespace) else {
        if let Ok(count) = trimmed.parse::<usize>() {
            return if (1..=MAX_SUBAGENT_COUNT).contains(&count) {
                Err(SubagentParseError::MissingTask)
            } else {
                Err(SubagentParseError::InvalidCount)
            };
        }
        return Ok(SubagentRequest {
            count: 1,
            task: trimmed.to_string(),
        });
    };

    let Ok(count) = first.parse::<usize>() else {
        return Ok(SubagentRequest {
            count: 1,
            task: trimmed.to_string(),
        });
    };
    if !(1..=MAX_SUBAGENT_COUNT).contains(&count) {
        return Err(SubagentParseError::InvalidCount);
    }

    let task = rest.trim();
    if task.is_empty() {
        return Err(SubagentParseError::MissingTask);
    }

    Ok(SubagentRequest {
        count,
        task: task.to_string(),
    })
}

fn numbered_subagent_tasks(count: usize, task: &str) -> Vec<String> {
    let task = task.trim();
    if count == 1 {
        return vec![task.to_string()];
    }
    (1..=count)
        .map(|idx| {
            format!(
                "Sub-agent {idx}/{count}: Work independently on this shared task. Focus on a distinct angle, avoid copying other agents, and return concrete findings.\n\nTask: {task}"
            )
        })
        .collect()
}

fn task_pieces<'a>(pieces: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    pieces
        .into_iter()
        .map(strip_list_marker)
        .map(str::trim)
        .filter(|task| !task.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn strip_list_marker(task: &str) -> &str {
    let task = task.trim_start();
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = task.strip_prefix(marker) {
            return rest;
        }
    }
    let digit_end = task
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .last()
        .map(|(idx, ch)| idx + ch.len_utf8());
    let Some(digit_end) = digit_end else {
        return task;
    };
    let suffix = &task[digit_end..];
    suffix
        .strip_prefix(". ")
        .or_else(|| suffix.strip_prefix(") "))
        .unwrap_or(task)
}

fn swarm_run_command(tasks: &[String]) -> String {
    format!("/swarm-run {}", tasks.join("; "))
}

fn format_swarm_preview(lang: &str, tasks: &[String], run_command: &str) -> String {
    let mut lines = vec![format!(
        "{} ({}):",
        i18n::t("msg.swarm.preview_header", lang),
        tasks.len()
    )];
    lines.extend(
        tasks
            .iter()
            .enumerate()
            .map(|(idx, task)| format!("{}. {}", idx + 1, task)),
    );
    lines.push(String::new());
    lines.push(i18n::t("msg.swarm.preview_hint", lang).to_string());
    lines.push(run_command.to_string());
    lines.join("\n")
}

fn failed_swarm_task_labels(status: Option<&SwarmStatus>) -> Vec<String> {
    let Some(status) = status else {
        return Vec::new();
    };
    let mut tasks = Vec::new();
    for agent in &status.agents {
        if agent.status != code_cli_core::swarm::SwarmProgressStatus::Failed {
            continue;
        }
        if agent.agent_id == "agent-tool" {
            continue;
        }
        if !tasks.iter().any(|task| task == &agent.task_label) {
            tasks.push(agent.task_label.clone());
        }
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_SUBAGENT_COUNT, SubagentParseError, SubagentRequest, failed_swarm_task_labels,
        numbered_subagent_tasks, parse_subagent_request, parse_swarm_tasks, swarm_run_command,
    };
    use crate::app::{SwarmAgentStatus, SwarmStatus};

    #[test]
    fn parse_swarm_tasks_accepts_semicolon_list() {
        assert_eq!(
            parse_swarm_tasks("inspect ui; fix parser ; write tests"),
            vec!["inspect ui", "fix parser", "write tests"]
        );
    }

    #[test]
    fn parse_swarm_tasks_accepts_multiline_markdown_list() {
        assert_eq!(
            parse_swarm_tasks("- inspect ui\n2. fix parser\n3) write tests\n* verify"),
            vec!["inspect ui", "fix parser", "write tests", "verify"]
        );
    }

    #[test]
    fn swarm_run_command_uses_editable_canonical_form() {
        let tasks = vec!["inspect ui".to_string(), "write tests".to_string()];

        assert_eq!(
            swarm_run_command(&tasks),
            "/swarm-run inspect ui; write tests"
        );
    }

    #[test]
    fn parse_subagent_request_keeps_legacy_single_task() {
        assert_eq!(
            parse_subagent_request("review the parser"),
            Ok(SubagentRequest {
                count: 1,
                task: "review the parser".to_string()
            })
        );
    }

    #[test]
    fn parse_subagent_request_accepts_count_prefix() {
        assert_eq!(
            parse_subagent_request("3 review the parser"),
            Ok(SubagentRequest {
                count: 3,
                task: "review the parser".to_string()
            })
        );
    }

    #[test]
    fn parse_subagent_request_rejects_missing_task() {
        assert_eq!(
            parse_subagent_request(""),
            Err(SubagentParseError::MissingTask)
        );
        assert_eq!(
            parse_subagent_request("3   "),
            Err(SubagentParseError::MissingTask)
        );
    }

    #[test]
    fn parse_subagent_request_rejects_invalid_count() {
        assert_eq!(
            parse_subagent_request("0 review"),
            Err(SubagentParseError::InvalidCount)
        );
        assert_eq!(
            parse_subagent_request(&format!("{} review", MAX_SUBAGENT_COUNT + 1)),
            Err(SubagentParseError::InvalidCount)
        );
    }

    #[test]
    fn numbered_subagent_tasks_wrap_shared_task() {
        let tasks = numbered_subagent_tasks(2, "review the parser");

        assert_eq!(tasks.len(), 2);
        assert!(tasks[0].contains("Sub-agent 1/2"));
        assert!(tasks[1].contains("Sub-agent 2/2"));
        assert!(tasks[0].contains("Task: review the parser"));
    }

    #[test]
    fn failed_swarm_tasks_excludes_completed_and_direct_agent_tool() {
        let status = SwarmStatus {
            total_tasks: 3,
            completed_tasks: 1,
            failed_tasks: 2,
            agents: vec![
                SwarmAgentStatus {
                    agent_id: "agent-1".to_string(),
                    task_id: "task-1".to_string(),
                    task_label: "fix parser".to_string(),
                    status: code_cli_core::swarm::SwarmProgressStatus::Failed,
                    preview: Some("error".to_string()),
                },
                SwarmAgentStatus {
                    agent_id: "agent-2".to_string(),
                    task_id: "task-2".to_string(),
                    task_label: "write tests".to_string(),
                    status: code_cli_core::swarm::SwarmProgressStatus::Completed,
                    preview: None,
                },
                SwarmAgentStatus {
                    agent_id: "agent-tool".to_string(),
                    task_id: "agent-tool".to_string(),
                    task_label: "Agent tool".to_string(),
                    status: code_cli_core::swarm::SwarmProgressStatus::Failed,
                    preview: Some("error".to_string()),
                },
            ],
            expires_at: None,
        };

        assert_eq!(failed_swarm_task_labels(Some(&status)), vec!["fix parser"]);
    }
}
