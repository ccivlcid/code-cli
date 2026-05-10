//! Slash command `/talk` — interject mid-turn.
//!
//! `/talk <text>` interrupts the in-flight turn (if any) and queues `<text>`
//! as the next user message. Use it when the model is heading in the wrong
//! direction and you need to redirect it now rather than after it finishes.
//!
//! Unlike `/whisper` (which queues without interrupting), `/talk` cancels the
//! current turn first. The actual cancel + queue happens in `actions::pending`
//! because that is the only place with mutable access to the `event_rx` that
//! `cancel_streaming` needs to clear.
use super::PendingAction;
use crate::*;

const HELP: &str = "Usage:\n  \
                    /talk <text>\n\
                    Interrupts the running response and starts a new turn with \
                    <text>. Use /whisper instead if you want to wait for the \
                    current response to finish.";

pub(super) fn cmd_talk(app: &mut App, arg: &str) {
    let text = arg.trim();
    if matches!(text, "" | "help" | "--help" | "-h" | "?") {
        let body = if text.is_empty() {
            i18n::t("msg.talk.usage", app.lang()).to_string()
        } else {
            HELP.to_string()
        };
        app.push_system_msg(body);
        return;
    }

    if text.starts_with('/') {
        // `/talk /clear` etc. would either bypass cancel semantics or recurse.
        app.push_system_msg(i18n::t("msg.talk.no_slash", app.lang()).to_string());
        return;
    }

    app.pending_action = Some(PendingAction::TalkInterject(text.to_string()));
}
