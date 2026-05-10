//! AskUser answer capture.

use super::shared::{enter_inserts_newline, handle_input_editing, handle_workspace_key};
use crate::{App, ChatMessage};
use crossterm::event::KeyCode;

pub(crate) fn handle_key_ask_user(app: &mut App, key: crossterm::event::KeyEvent) {
    if handle_workspace_key(app, key) {
        return;
    }
    match key.code {
        KeyCode::Enter if enter_inserts_newline(key) => app.input_insert('\n'),
        KeyCode::Enter if app.consume_paste_submit_guard() => {}
        KeyCode::Enter => submit_ask_user_answer(app),
        KeyCode::Esc => cancel_ask_user(app),
        _ => {
            handle_input_editing(app, key);
        }
    }
}

fn submit_ask_user_answer(app: &mut App) {
    let answer = crate::app::input::expand_paste_placeholders(&app.input, &app.pasted_chunks);
    let trimmed = answer.trim();
    if trimmed.is_empty() {
        app.toast = Some(crate::Toast::new(
            "AskUser answer cannot be empty.".to_string(),
            std::time::Duration::from_secs(2),
        ));
        return;
    }
    app.input_clear();
    app.input_history.push(answer.clone());
    if let Some(prompt) = app.pending_ask_user.take() {
        app.messages.push(ChatMessage {
            role: "user".to_string(),
            content: answer.clone(),
        });
        app.pending_decision = None;
        let _ = prompt.response_tx.send(answer);
        app.set_turn_notice(
            crate::ActivityStatus::Running,
            "Continuing",
            "Answer delivered to AskUser",
            None,
        );
    }
}

fn cancel_ask_user(app: &mut App) {
    app.input_clear();
    if let Some(prompt) = app.pending_ask_user.take() {
        app.push_system_msg("AskUser cancelled by user.".to_string());
        let _ = prompt
            .response_tx
            .send("The user cancelled this question.".to_string());
    }
}
