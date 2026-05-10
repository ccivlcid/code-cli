//! Slash command `/paste` — capture the clipboard image and attach it.
//!
//! Text paste is already handled by the OS (Ctrl+V → `Event::Paste(text)` via
//! `paste_native`). What was missing was a path for clipboard *images* —
//! screenshots, copied bitmaps from a browser, etc. `/paste` reads the image
//! out of the system clipboard, writes it to `~/.code-cli/.tmp/`, and splices
//! the path into the input as an `@<path>` mention. The mention pipeline then
//! attaches the file to the next user message exactly like a manual `@file`.
use crate::event::clipboard_image::{self, CaptureError};
use crate::*;

const HELP: &str = "Usage:\n  \
                    /paste\n\
                    Captures an image from the system clipboard, writes it as PNG \
                    under ~/.code-cli/.tmp/, and inserts it into the input as an \
                    @<path> mention. Falls back to no-op (with an explanatory \
                    message) when the clipboard does not contain an image.\n\n\
                    Tip: pressing Ctrl+V with an image-only clipboard now \
                    triggers the same flow automatically — the slash command \
                    is only needed when the clipboard also has text.";

pub(super) fn cmd_paste(app: &mut App, arg: &str) {
    let trimmed = arg.trim();
    if matches!(trimmed, "help" | "--help" | "-h" | "?") {
        app.push_system_msg(HELP.to_string());
        return;
    }
    if !trimmed.is_empty() {
        // /paste takes no argument; reject anything else loudly so users do
        // not mistake "/paste foo" for a generic "paste this text" command
        // (text pastes are handled by Ctrl+V already).
        app.push_system_msg(i18n::t("msg.paste.no_args", app.lang()).to_string());
        return;
    }

    if matches!(try_paste_clipboard_image(app), PasteOutcome::Empty) {
        app.push_system_msg(i18n::t("msg.paste.empty", app.lang()).to_string());
    }
}

/// Outcome of `try_paste_clipboard_image`. `Captured` means a mention was
/// inserted; `Empty` means the clipboard held no image (caller decides
/// whether to surface that to the user); `Failed` means a system message
/// has already been pushed describing the underlying error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasteOutcome {
    Captured,
    Empty,
    Failed,
}

/// Try to capture a clipboard image and insert it as an `@<path>` mention.
/// Used by both `/paste` (explicit, surfaces "no image" message on Empty)
/// and the empty-Ctrl+V fallback in `event::handle_paste_event` (silent on
/// Empty). Pulling the body out of `cmd_paste` keeps the two callers in
/// sync — a regression in one is a regression in both.
pub(crate) fn try_paste_clipboard_image(app: &mut App) -> PasteOutcome {
    match clipboard_image::try_capture_image() {
        Ok(path) => {
            let mention = format!("@{} ", normalize_for_mention(&path));
            app.input_insert_str(&mention);
            app.push_system_msg(
                i18n::t("msg.paste.captured", app.lang())
                    .replace("{path}", &path.display().to_string()),
            );
            PasteOutcome::Captured
        }
        Err(CaptureError::Empty) => PasteOutcome::Empty,
        Err(other) => {
            app.push_system_msg(format!(
                "{}: {other}",
                i18n::t("msg.paste.failed", app.lang())
            ));
            PasteOutcome::Failed
        }
    }
}

/// On Windows, mention paths land back in the prompt with backslashes. The
/// mention parser handles both, but forward slashes survive shell-style
/// copy/paste better, so canonicalize on the way in.
fn normalize_for_mention(path: &std::path::Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_for_mention_uses_forward_slashes_on_any_platform() {
        let p = std::path::Path::new("C:\\Users\\me\\foo.png");
        assert_eq!(normalize_for_mention(p), "C:/Users/me/foo.png");
    }

    #[test]
    fn normalize_for_mention_passes_through_already_unix_paths() {
        let p = std::path::Path::new("/home/me/foo.png");
        assert_eq!(normalize_for_mention(p), "/home/me/foo.png");
    }
}
