//! Slash command — `/cron` task management. The interval-based `/loop` was
//! retired in favor of `/ralph` (self-referential continuation loop), so
//! interval parsing helpers were dropped along with it.

use super::PendingAction;
use crate::*;

#[derive(Debug, PartialEq, Eq)]
enum CronCommand {
    List,
    Remove(String),
    Usage,
}

pub(super) fn cmd_cron(app: &mut App, arg: &str) {
    match parse_cron_command(arg) {
        CronCommand::List => {
            app.pending_action = Some(PendingAction::CronList);
        }
        CronCommand::Remove(id) => {
            app.pending_action = Some(PendingAction::CronRemove(id));
        }
        CronCommand::Usage => {
            app.messages.push(ChatMessage {
                role: "system".to_string(),
                content: i18n::t("msg.cron.usage", app.lang()).to_string(),
            });
        }
    }
}

fn parse_cron_command(arg: &str) -> CronCommand {
    let mut parts = arg.trim().splitn(2, char::is_whitespace);
    let command = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();

    match command {
        "" | "list" => CronCommand::List,
        "remove" | "rm" | "delete" if rest.is_empty() => CronCommand::Usage,
        "remove" | "rm" | "delete" => CronCommand::Remove(rest.to_string()),
        _ => CronCommand::Usage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cron_remove_requires_id() {
        assert_eq!(parse_cron_command("remove"), CronCommand::Usage);
        assert_eq!(parse_cron_command("remove   "), CronCommand::Usage);
        assert_eq!(parse_cron_command("rm"), CronCommand::Usage);
        assert_eq!(parse_cron_command("delete"), CronCommand::Usage);
    }

    #[test]
    fn parse_cron_remove_accepts_id() {
        assert_eq!(
            parse_cron_command("remove cron-123"),
            CronCommand::Remove("cron-123".to_string())
        );
        assert_eq!(
            parse_cron_command("rm   cron-123"),
            CronCommand::Remove("cron-123".to_string())
        );
        assert_eq!(
            parse_cron_command("delete cron-123"),
            CronCommand::Remove("cron-123".to_string())
        );
    }
}
