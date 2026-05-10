use super::PendingAction;
use crate::mcp_config::{split_command_line, validate_server_name};
use crate::mcp_ui::{open_mcp_custom, open_mcp_dashboard};
use crate::{App, ChatMessage};
use code_cli_core::config::McpServerConfig;

pub(crate) fn cmd_mcp(app: &mut App, arg: &str) {
    if arg.trim().is_empty() {
        open_mcp_dashboard(app);
        return;
    }
    let tokens = match split_command_line(arg) {
        Ok(tokens) => tokens,
        Err(e) => {
            show_mcp_error(app, e);
            return;
        }
    };
    let Some(action) = tokens.first().map(String::as_str) else {
        app.pending_action = Some(PendingAction::McpList);
        return;
    };
    match action {
        "list" | "ls" => app.pending_action = Some(PendingAction::McpList),
        "custom" => open_mcp_custom(app),
        "ui" | "dashboard" => open_mcp_dashboard(app),
        "add" => cmd_mcp_add(app, &tokens[1..]),
        "edit" | "update" | "set" => cmd_mcp_edit(app, &tokens[1..]),
        "remove" | "delete" | "del" | "rm" => cmd_mcp_remove(app, &tokens[1..]),
        "reload" => cmd_mcp_reload(app, &tokens[1..]),
        "help" => show_mcp_usage(app),
        _ => show_mcp_error(app, format!("unknown /mcp action: {action}")),
    }
}

fn cmd_mcp_add(app: &mut App, args: &[String]) {
    let Some((name, command, tool_args)) = parse_server_command(args) else {
        show_mcp_usage(app);
        return;
    };
    if let Err(e) = validate_server_name(name) {
        show_mcp_error(app, e);
        return;
    }
    if app.config.mcp.contains_key(name) {
        show_mcp_error(app, format!("MCP server already exists: {name}"));
        return;
    }
    app.pending_action = Some(PendingAction::McpAdd {
        name: name.to_string(),
        config: new_server_config(app, command, tool_args),
    });
}

fn cmd_mcp_edit(app: &mut App, args: &[String]) {
    let Some((name, command, tool_args)) = parse_server_command(args) else {
        show_mcp_usage(app);
        return;
    };
    if let Err(e) = validate_server_name(name) {
        show_mcp_error(app, e);
        return;
    }
    let Some(existing) = app.config.mcp.get(name) else {
        show_mcp_error(app, format!("MCP server not found: {name}"));
        return;
    };
    let mut config = existing.clone();
    config.command = command.to_string();
    config.args = tool_args.to_vec();
    if config.cwd.is_none() {
        config.cwd = Some(app.cwd.clone());
    }
    app.pending_action = Some(PendingAction::McpEdit {
        name: name.to_string(),
        config,
    });
}

fn cmd_mcp_remove(app: &mut App, args: &[String]) {
    let Some(name) = single_name_arg(args) else {
        show_mcp_usage(app);
        return;
    };
    if !app.config.mcp.contains_key(name) {
        show_mcp_error(app, format!("MCP server not found: {name}"));
        return;
    }
    app.pending_action = Some(PendingAction::McpRemove(name.to_string()));
}

fn cmd_mcp_reload(app: &mut App, args: &[String]) {
    match args {
        [] => app.pending_action = Some(PendingAction::McpReload(None)),
        [name] if app.config.mcp.contains_key(name) => {
            app.pending_action = Some(PendingAction::McpReload(Some(name.to_string())));
        }
        [name] => show_mcp_error(app, format!("MCP server not found: {name}")),
        _ => show_mcp_usage(app),
    }
}

fn new_server_config(app: &App, command: &str, args: &[String]) -> McpServerConfig {
    McpServerConfig {
        command: command.to_string(),
        args: args.to_vec(),
        cwd: Some(app.cwd.clone()),
        auto_restart: true,
        ..Default::default()
    }
}

fn parse_server_command(args: &[String]) -> Option<(&str, &str, &[String])> {
    match args {
        [name, command, rest @ ..] if !command.trim().is_empty() => {
            Some((name.as_str(), command.as_str(), rest))
        }
        _ => None,
    }
}

fn single_name_arg(args: &[String]) -> Option<&str> {
    match args {
        [name] => Some(name.as_str()),
        _ => None,
    }
}

fn show_mcp_usage(app: &mut App) {
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: [
            "MCP usage:",
            "  /mcp",
            "  /mcp list",
            "  /mcp custom",
            "  /mcp add <name> <command> [args...]",
            "  /mcp edit <name> <command> [args...]",
            "  /mcp remove <name>",
            "  /mcp reload [name]",
            "",
            "Example:",
            "  /mcp add filesystem npx.cmd -y @modelcontextprotocol/server-filesystem C:/repo",
        ]
        .join("\n"),
    });
}

fn show_mcp_error(app: &mut App, message: impl Into<String>) {
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!("MCP: {}", message.into()),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_args_keeps_quoted_windows_paths() {
        let tokens =
            split_command_line(r#"add fs "C:\Program Files\nodejs\npx.cmd" -y pkg "C:/my repo""#)
                .unwrap();

        assert_eq!(tokens[0], "add");
        assert_eq!(tokens[1], "fs");
        assert_eq!(tokens[2], r"C:\Program Files\nodejs\npx.cmd");
        assert_eq!(tokens[5], "C:/my repo");
    }

    #[test]
    fn validates_server_names_for_toml_keys() {
        assert!(validate_server_name("github-tools").is_ok());
        assert!(validate_server_name("github.tools").is_err());
    }
}
