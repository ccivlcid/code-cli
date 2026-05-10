//! Slash commands — lifecycle hook registry: list/reload/events.
//!
//! 사용법:
//!   /hook                  → 현재 등록된 hook을 이벤트별로 출력
//!   /hook list             → 위와 동일
//!   /hook reload           → 디스크/스킬에서 hook을 다시 로드
//!   /hook events           → 지원되는 lifecycle 이벤트 목록과 등록 여부

use crate::*;
use code_cli_core::hooks::{HookDefinition, HookEvent};

/// 표준 출력 순서를 위해 정의된 이벤트 카탈로그.
/// `(event, label)` 쌍은 `/hook events` 출력에도 그대로 사용된다.
const ALL_EVENTS: &[(HookEvent, &str)] = &[
    (HookEvent::PreToolUse, "tool 실행 직전 (block 가능)"),
    (HookEvent::PostToolUse, "tool 실행 직후"),
    (HookEvent::UserPromptSubmit, "사용자 입력 제출 시"),
    (HookEvent::Notification, "알림 발생 시"),
    (HookEvent::Stop, "턴 종료 시 (continuation veto 가능)"),
    (HookEvent::SubagentStop, "sub-agent 종료 시"),
    (HookEvent::PreCompact, "compaction 직전"),
    (HookEvent::SessionStart, "세션 시작"),
    (HookEvent::SessionEnd, "세션 종료"),
    (HookEvent::PreMessage, "LLM API 호출 직전 (HFC 전용)"),
    (
        HookEvent::PostMessage,
        "어시스턴트 메시지 완료 직후 (HFC 전용)",
    ),
];

pub(super) fn cmd_hook(app: &mut App, arg: &str) {
    let arg = arg.trim();
    let mut parts = arg.splitn(2, ' ');
    let sub = parts.next().unwrap_or("").trim();

    match sub {
        "" | "list" => list_hooks(app),
        "reload" => reload_hooks(app),
        "events" => list_events(app),
        _ => {
            app.push_system_msg(i18n::t("msg.hook.usage", app.lang()).to_string());
        }
    }
}

fn list_hooks(app: &mut App) {
    let total = app.engine.hooks.hook_count();
    if total == 0 {
        app.push_system_msg(i18n::t("msg.hook.no_hooks", app.lang()).to_string());
        return;
    }

    let mut lines = Vec::with_capacity(total + ALL_EVENTS.len() + 1);
    lines.push(format!(
        "{} ({} {}):",
        i18n::t("msg.hook.list_header", app.lang()),
        total,
        i18n::t("msg.hook.registered", app.lang()),
    ));

    // ALL_EVENTS 순서로 walking → 출력이 항상 안정적.
    for (event, _) in ALL_EVENTS {
        let defs = app.engine.hooks.for_event(*event);
        if defs.is_empty() {
            continue;
        }
        lines.push(format!("  {} ({})", event.as_pascal(), defs.len()));
        for def in defs {
            lines.push(format_hook_line(def));
        }
    }

    app.push_system_msg(lines.join("\n"));
}

fn reload_hooks(app: &mut App) {
    let count = app.engine.reload_hooks();
    if count == 0 {
        app.push_system_msg(i18n::t("msg.hook.reloaded_none", app.lang()).to_string());
    } else {
        app.push_system_msg(format!(
            "{} \u{2014} {} {} {}.",
            i18n::t("msg.hook.reloaded", app.lang()),
            count,
            i18n::t("msg.hook.registered", app.lang()),
            i18n::t("msg.hook.active", app.lang()),
        ));
    }
}

fn list_events(app: &mut App) {
    let lines: Vec<String> = ALL_EVENTS
        .iter()
        .map(|(event, desc)| {
            let mark = if app.engine.hooks.has_hooks(*event) {
                "●"
            } else {
                "○"
            };
            let count = app.engine.hooks.for_event(*event).len();
            let count_suffix = if count > 0 {
                format!(" ({})", count)
            } else {
                String::new()
            };
            format!(
                "  {} {}{} — {}",
                mark,
                event.as_pascal(),
                count_suffix,
                desc
            )
        })
        .collect();
    app.push_system_msg(format!(
        "{} ({} {}, {}):\n{}",
        i18n::t("msg.hook.events_header", app.lang()),
        ALL_EVENTS.len(),
        i18n::t("msg.hook.supported", app.lang()),
        i18n::t("msg.hook.registered_mark", app.lang()),
        lines.join("\n")
    ));
}

/// 단일 hook을 들여쓰기된 두 줄로 표현.
/// matcher가 없으면 tool_filter, 둘 다 없으면 `*`로 표시한다.
fn format_hook_line(def: &HookDefinition) -> String {
    let label = def
        .name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(def.kind.as_str());
    let scope = match (&def.matcher, def.tool_filter.as_slice()) {
        (Some(m), _) if !m.is_empty() => format!("matcher={}", m),
        (_, []) => "matcher=*".to_string(),
        (_, filters) => format!("filter={}", filters.join("|")),
    };
    let blocking = if def.blocking { " [blocking]" } else { "" };
    let cmd = trim_command(&def.command);
    format!(
        "    • [{label}] {scope} timeout={t}s{blocking}\n        $ {cmd}",
        t = def.timeout_secs
    )
}

fn trim_command(cmd: &str) -> String {
    const MAX: usize = 80;
    let one_line: String = cmd.replace('\n', " ⏎ ");
    if one_line.chars().count() <= MAX {
        return one_line;
    }
    let mut truncated: String = one_line.chars().take(MAX).collect();
    truncated.push('…');
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(name: &str, command: &str, matcher: Option<&str>, blocking: bool) -> HookDefinition {
        HookDefinition {
            name: Some(name.to_string()),
            kind: "command".to_string(),
            command: command.to_string(),
            matcher: matcher.map(|s| s.to_string()),
            tool_filter: vec![],
            timeout_secs: 30,
            blocking,
        }
    }

    #[test]
    fn format_hook_line_includes_label_and_command() {
        let d = def("preflight", "echo hi", Some("Bash"), false);
        let line = format_hook_line(&d);
        assert!(line.contains("[preflight]"));
        assert!(line.contains("matcher=Bash"));
        assert!(line.contains("echo hi"));
        assert!(line.contains("timeout=30s"));
        assert!(!line.contains("[blocking]"));
    }

    #[test]
    fn format_hook_line_marks_blocking() {
        let d = def("guard", "/bin/true", None, true);
        let line = format_hook_line(&d);
        assert!(line.contains("[blocking]"));
        assert!(line.contains("matcher=*"));
    }

    #[test]
    fn format_hook_line_uses_tool_filter_when_no_matcher() {
        let mut d = def("filter", "true", None, false);
        d.tool_filter = vec!["Bash".into(), "Read".into()];
        let line = format_hook_line(&d);
        assert!(line.contains("filter=Bash|Read"));
    }

    #[test]
    fn trim_command_truncates_long_input() {
        let long = "x".repeat(200);
        let trimmed = trim_command(&long);
        assert!(trimmed.chars().count() <= 81);
        assert!(trimmed.ends_with('…'));
    }

    #[test]
    fn trim_command_inlines_newlines() {
        assert!(trim_command("a\nb\nc").contains("⏎"));
    }

    #[test]
    fn all_events_covers_every_hook_event() {
        // 새 이벤트가 추가되면 카탈로그도 업데이트되어야 한다.
        let listed: std::collections::HashSet<_> =
            ALL_EVENTS.iter().map(|(e, _)| e.as_pascal()).collect();
        for variant in [
            HookEvent::PreToolUse,
            HookEvent::PostToolUse,
            HookEvent::UserPromptSubmit,
            HookEvent::Notification,
            HookEvent::Stop,
            HookEvent::SubagentStop,
            HookEvent::PreCompact,
            HookEvent::SessionStart,
            HookEvent::SessionEnd,
            HookEvent::PreMessage,
            HookEvent::PostMessage,
        ] {
            assert!(
                listed.contains(variant.as_pascal()),
                "missing from ALL_EVENTS: {}",
                variant.as_pascal()
            );
        }
    }
}
