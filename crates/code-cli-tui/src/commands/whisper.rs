//! Slash command `/whisper` — explicit form of the existing in-stream queueing.
//!
//! `/whisper <text>` queues `<text>` as the next user message. The current
//! response is left running; the queued message is delivered automatically a
//! couple of frames after the turn finishes, the same path Enter uses while
//! streaming.
//!
//! This exists so the user can express the choice ("queue this for after the
//! current response finishes") without remembering whether to press Enter
//! mid-stream — and so it works identically before, during, or after a turn.
use crate::*;

const HELP: &str = "Usage:\n  \
                    /whisper <text>\n\
                    Queues <text> as the next user message. The current response \
                    keeps running and the whisper joins right after it finishes.";

pub(super) fn cmd_whisper(app: &mut App, arg: &str) {
    let text = arg.trim();
    if matches!(text, "" | "help" | "--help" | "-h" | "?") {
        let body = if text.is_empty() {
            i18n::t("msg.whisper.usage", app.lang()).to_string()
        } else {
            HELP.to_string()
        };
        app.push_system_msg(body);
        return;
    }

    if text.starts_with('/') {
        // Recursive whisper would either silently drop the slash command or
        // execute it on a different turn boundary than the user expects. Reject
        // explicitly so the failure mode is loud, not silent.
        app.push_system_msg(i18n::t("msg.whisper.no_slash", app.lang()).to_string());
        return;
    }

    let replaced = app.queued_message.is_some();
    app.queued_message = Some(text.to_string());

    if !app.is_streaming {
        // Nothing is running, so flush the queue ourselves on the next frame.
        // Without this, a /whisper issued at idle would sit in the queue
        // forever waiting for a turn that never starts.
        app.queued_submit_frame = app.frame.wrapping_add(2);
    }

    let key = if replaced {
        "msg.whisper.replaced"
    } else if app.is_streaming {
        "msg.whisper.queued"
    } else {
        "msg.whisper.scheduled"
    };
    app.push_system_msg(format!(
        "{} \u{2014} {}",
        i18n::t(key, app.lang()),
        short_preview(text)
    ));
}

fn short_preview(text: &str) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > 80 {
        let head: String = collapsed.chars().take(77).collect();
        format!("{head}...")
    } else {
        collapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_preview_trims_long_input() {
        let long = "a".repeat(200);
        let p = short_preview(&long);
        assert!(p.ends_with("..."));
        assert!(p.chars().count() <= 80);
    }

    #[test]
    fn short_preview_collapses_internal_whitespace() {
        assert_eq!(short_preview("hello   world\n\nfoo"), "hello world foo");
    }

    #[test]
    fn short_preview_passes_through_short_input_unchanged() {
        assert_eq!(short_preview("brief"), "brief");
    }
}
