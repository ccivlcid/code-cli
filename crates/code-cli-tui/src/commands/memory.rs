//! Slash commands — project memory (remember, forget, memory).

use crate::*;
use code_cli_core::memory::ProjectMemory;

pub(super) fn cmd_remember(app: &mut App, arg: &str) {
    let mut parts2 = arg.splitn(2, ' ');
    let key = parts2.next().unwrap_or("").trim();
    let value = parts2.next().unwrap_or("").trim();
    if key.is_empty() || value.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.memory.usage_remember", app.lang()).to_string(),
        });
        return;
    }
    if !ProjectMemory::is_valid_key(key) {
        app.push_system_msg(invalid_memory_key_message(key, app.lang()));
        return;
    }
    match app.engine.remember(key, value) {
        Ok(()) => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: format!(
                    "{}: {} = {}",
                    i18n::t("msg.remembered", app.lang()),
                    key,
                    value
                ),
            });
        }
        Err(e) => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: format!("{}: {}", i18n::t("msg.memory.save_failed", app.lang()), e),
            });
        }
    }
}

pub(super) fn cmd_forget(app: &mut App, arg: &str) {
    if arg.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.memory.usage_forget", app.lang()).to_string(),
        });
    } else if !ProjectMemory::is_valid_key(arg) {
        app.push_system_msg(invalid_memory_key_message(arg, app.lang()));
    } else if app.engine.forget(arg) {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!("{}: {}", i18n::t("msg.forgot", app.lang()), arg),
        });
    } else {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!("{}: {}", i18n::t("msg.no_memory", app.lang()), arg),
        });
    }
}

pub(super) fn cmd_memory(app: &mut App, arg: &str) {
    let arg = arg.trim();
    if !arg.is_empty() {
        cmd_memory_subcommand(app, arg);
        return;
    }
    list_memories(app);
}

fn cmd_memory_subcommand(app: &mut App, arg: &str) {
    let mut parts = arg.splitn(2, char::is_whitespace);
    let subcommand = parts.next().unwrap_or("").trim();
    let rest = parts.next().unwrap_or("").trim();

    match subcommand {
        "" | "list" | "ls" => list_memories(app),
        "set" | "add" | "remember" => cmd_remember(app, rest),
        "remove" | "rm" | "delete" | "forget" => cmd_forget(app, rest),
        _ => app.push_system_msg(memory_usage(app.lang())),
    }
}

fn list_memories(app: &mut App) {
    let entries = app.engine.memory.list();
    if entries.is_empty() {
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: i18n::t("msg.no_memories", app.lang()).to_string(),
        });
        return;
    }
    let lines: Vec<String> = entries
        .iter()
        .map(|e| format!("  {}: {}", e.key, e.value))
        .collect();
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "{} ({}):\n{}",
            i18n::t("msg.memory.list_header", app.lang()),
            entries.len(),
            lines.join("\n")
        ),
    });
}

fn memory_usage(lang: &str) -> String {
    format!(
        "{}\n  /memory\n  /memory set <key> <value>\n  /memory forget <key>",
        i18n::t("msg.memory.list_header", lang)
    )
}

fn invalid_memory_key_message(key: &str, lang: &str) -> String {
    format!(
        "{} '{}'. {}",
        i18n::t("msg.memory.invalid_key", lang),
        key,
        i18n::t("msg.memory.invalid_key_hint", lang),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_key_error_message_names_invalid_key() {
        let message = invalid_memory_key_message("bad/key", "en");

        assert!(message.contains("bad/key"));
        assert!(message.contains("1-64"));
    }

    #[test]
    fn memory_usage_mentions_subcommands() {
        let message = memory_usage("en");

        assert!(message.contains("/memory set"));
        assert!(message.contains("/memory forget"));
    }
}
