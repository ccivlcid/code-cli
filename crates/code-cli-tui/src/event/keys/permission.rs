//! Permission prompt overlay.

use super::shared::handle_workspace_key;
use crate::App;
use crossterm::event::KeyCode;

pub(crate) fn handle_key_permission(app: &mut App, key: crossterm::event::KeyEvent) {
    if handle_workspace_key(app, key) {
        return;
    }
    match key.code {
        KeyCode::Char('y') | KeyCode::Char('1') => {
            send_perm_answer(app, code_cli_tools::PermissionAnswer::Allow)
        }
        KeyCode::Char('a') | KeyCode::Char('A') | KeyCode::Char('2') => {
            send_perm_answer(app, code_cli_tools::PermissionAnswer::AlwaysAllow);
        }
        KeyCode::Char('n') | KeyCode::Char('3') | KeyCode::Esc => {
            send_perm_answer(app, code_cli_tools::PermissionAnswer::Deny);
        }
        KeyCode::Enter => {
            let answer = match app.pending_permission.as_ref().map(|p| p.selected) {
                Some(0) => code_cli_tools::PermissionAnswer::Allow,
                Some(1) => code_cli_tools::PermissionAnswer::AlwaysAllow,
                _ => code_cli_tools::PermissionAnswer::Deny,
            };
            send_perm_answer(app, answer);
        }
        KeyCode::Up => {
            if let Some(perm) = &mut app.pending_permission {
                perm.selected = perm.selected.saturating_sub(1);
            }
        }
        KeyCode::Down => {
            if let Some(perm) = &mut app.pending_permission
                && perm.selected < 2
            {
                perm.selected += 1;
            }
        }
        _ => {}
    }
}

fn send_perm_answer(app: &mut App, answer: code_cli_tools::PermissionAnswer) {
    if let Some(perm) = app.pending_permission.take() {
        let continue_read_only = perm.input_summary.contains("3. Continue read-only");
        let answer_label = match &answer {
            code_cli_tools::PermissionAnswer::Allow => "allowed once",
            code_cli_tools::PermissionAnswer::AlwaysAllow => "always allowed",
            code_cli_tools::PermissionAnswer::Deny if continue_read_only => "read-only",
            code_cli_tools::PermissionAnswer::Deny => "denied",
        };
        app.workspace
            .record_permission_answered(&perm.tool_name, answer_label);
        if answer == code_cli_tools::PermissionAnswer::AlwaysAllow
            && let Ok(mut ctx) = app.engine.tool_ctx.try_write()
            && !ctx
                .session_allowed
                .iter()
                .any(|tool| tool == &perm.tool_name)
        {
            ctx.session_allowed.push(perm.tool_name.clone());
        }
        if answer == code_cli_tools::PermissionAnswer::Deny {
            // i18n templates carry a `{tool}` slot so localized strings
            // can vary the position of the tool name in the sentence; we
            // substitute here rather than using `format!` against a static
            // English literal so Korean (and future locales) read naturally.
            let key = if continue_read_only {
                "msg.perm_continued_readonly"
            } else {
                "msg.perm_denied_hint"
            };
            let template = crate::i18n::t(key, app.lang());
            app.push_system_msg(template.replace("{tool}", &perm.tool_name));
        }
        let _ = perm.response_tx.send(answer);
    }
}
