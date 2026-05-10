use crate::{App, BackgroundResult};

pub(crate) async fn pending_mcp_list(app: &mut App) {
    let statuses = app.mcp_runtime.statuses().await;
    if app.config.mcp.is_empty() {
        app.push_system_msg("No MCP servers configured.".to_string());
        return;
    }
    let mut rows = app
        .config
        .mcp
        .iter()
        .map(|(name, cfg)| {
            let status = statuses.get(name);
            let state = match status {
                Some(s) if s.connected => format!("connected, {} tools", s.tool_count),
                Some(s) => format!("stopped, {} cached tools", s.tool_count),
                None => "not connected".to_string(),
            };
            let args = if cfg.args.is_empty() {
                String::new()
            } else {
                format!(" {}", cfg.args.join(" "))
            };
            format!("  {name} - {state} | {}{}", cfg.command, args)
        })
        .collect::<Vec<_>>();
    rows.sort();
    app.push_system_msg(format!(
        "MCP servers ({}):\n{}",
        rows.len(),
        rows.join("\n")
    ));
}

pub(crate) fn pending_mcp_add(
    app: &mut App,
    name: String,
    config: code_cli_core::config::McpServerConfig,
) {
    let mut next_config = app.config.clone();
    next_config.mcp.insert(name.clone(), config.clone());
    spawn_mcp_connect(app, name, config, next_config, "added");
}

pub(crate) fn pending_mcp_edit(
    app: &mut App,
    name: String,
    config: code_cli_core::config::McpServerConfig,
) {
    let mut next_config = app.config.clone();
    next_config.mcp.insert(name.clone(), config.clone());
    spawn_mcp_connect(app, name, config, next_config, "updated");
}

pub(crate) fn pending_mcp_remove(app: &mut App, name: String) {
    if super::pending::reject_if_background_running(app) {
        return;
    }
    let mut next_config = app.config.clone();
    next_config.mcp.remove(&name);
    let runtime = app.mcp_runtime.clone();
    let registry = app.engine.registry.clone();
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_label = format!("Removing MCP server {name}...");
    tokio::spawn(async move {
        let removed = runtime.remove_server(&name, &registry).await;
        let _ = bg_tx.send(BackgroundResult::McpDone {
            config: Some(Box::new(next_config)),
            message: format!("MCP server '{name}' removed ({removed} tools unregistered)."),
        });
    });
}

pub(crate) fn pending_mcp_reload(app: &mut App, name: Option<String>) {
    if super::pending::reject_if_background_running(app) {
        return;
    }
    let configs = selected_mcp_configs(app, name);
    if configs.is_empty() {
        app.push_system_msg("No MCP servers to reload.".to_string());
        return;
    }
    spawn_mcp_reload(app, configs);
}

fn spawn_mcp_connect(
    app: &mut App,
    name: String,
    config: code_cli_core::config::McpServerConfig,
    next_config: code_cli_core::AppConfig,
    action: &'static str,
) {
    if super::pending::reject_if_background_running(app) {
        return;
    }
    let runtime_config = mcp_runtime_config(&config, &app.cwd);
    let runtime = app.mcp_runtime.clone();
    let registry = app.engine.registry.clone();
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_label = format!("Connecting MCP server {name}...");
    tokio::spawn(async move {
        match runtime
            .connect_server(&name, &runtime_config, &registry)
            .await
        {
            Ok(report) => {
                let _ = bg_tx.send(BackgroundResult::McpDone {
                    config: Some(Box::new(next_config)),
                    message: format!(
                        "MCP server '{name}' {action}: {} tools registered.",
                        report.tool_count
                    ),
                });
            }
            Err(e) => {
                let _ = bg_tx.send(BackgroundResult::McpFailed(format!("{name}: {e}")));
            }
        }
    });
}

fn spawn_mcp_reload(app: &mut App, configs: Vec<(String, code_cli_core::config::McpServerConfig)>) {
    let runtime = app.mcp_runtime.clone();
    let registry = app.engine.registry.clone();
    let cwd = app.cwd.clone();
    let (bg_tx, bg_rx) = tokio::sync::mpsc::unbounded_channel();
    app.bg_tasks.general_rx = Some(bg_rx);
    app.bg_tasks.general_label = "Reloading MCP servers...".to_string();
    tokio::spawn(async move {
        let mut lines = Vec::new();
        for (name, config) in configs {
            let runtime_config = mcp_runtime_config(&config, &cwd);
            match runtime
                .connect_server(&name, &runtime_config, &registry)
                .await
            {
                Ok(report) => lines.push(format!("  {name}: {} tools", report.tool_count)),
                Err(e) => lines.push(format!("  {name}: ERROR {e}")),
            }
        }
        let _ = bg_tx.send(BackgroundResult::McpDone {
            config: None,
            message: format!("MCP reload complete:\n{}", lines.join("\n")),
        });
    });
}

fn selected_mcp_configs(
    app: &App,
    name: Option<String>,
) -> Vec<(String, code_cli_core::config::McpServerConfig)> {
    match name {
        Some(name) => app
            .config
            .mcp
            .get(&name)
            .cloned()
            .map(|config| vec![(name, config)])
            .unwrap_or_default(),
        None => app
            .config
            .mcp
            .iter()
            .map(|(name, config)| (name.clone(), config.clone()))
            .collect(),
    }
}

fn mcp_runtime_config(
    config: &code_cli_core::config::McpServerConfig,
    cwd_fallback: &str,
) -> code_cli_tools::mcp_runtime::McpServerRuntimeConfig {
    let cwd = config
        .cwd
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(cwd_fallback));
    code_cli_tools::mcp_runtime::McpServerRuntimeConfig {
        command: config.command.clone(),
        args: config.args.clone(),
        env: config.env.clone(),
        cwd: Some(cwd),
        timeout_secs: config.timeout_secs,
        auto_restart: config.auto_restart,
    }
}
