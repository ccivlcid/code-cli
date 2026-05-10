use anyhow::Result;
use clap::Parser;
use std::sync::Arc;

use code_cli_core::AppConfig;
use code_cli_core::agent_tool::{AgentRuntime, AgentTool};
use code_cli_index::GraphHandle;
use code_cli_tools::lsp::LspManager;
use code_cli_tools::lsp_client::LspServerConfig;
use code_cli_tools::mcp_runtime::McpRuntime;
use code_cli_tools::plan_worktree::PlanWorktreeState;
use code_cli_tools::task::TaskStore;

mod acp;
mod cli;
mod install;
mod print_mode;
mod runtime;

use crate::acp::CodeCliAcpFactory;
use crate::cli::{
    Cli, Commands, HeadlessSessionPolicy, apply_provider_override, env_truthy,
    resolve_exec_request, validate_cli_usage,
};
use crate::print_mode::run_print_mode;
use crate::runtime::{
    build_tool_registry, mcp_config_to_runtime_config, spawn_lsp_calls_enrichment,
};

fn main() -> Result<()> {
    let cli = Cli::parse();

    // The Tauri webview subcommand owns the OS main thread (tao requires
    // it on macOS and the runtime is process-singleton on every platform).
    // Dispatch it BEFORE tokio takes the main thread.
    #[cfg(feature = "tauri")]
    if let Some(Commands::PenShell { url }) = &cli.command {
        return code_cli_pen_shell::run(url);
    }

    let result = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run_main(cli));

    // TUI exit → close any spawned webview before the code-cli process
    // itself exits. No-op when --features tauri is off.
    code_cli_tools::dashboard::shutdown_dashboard();

    result
}

async fn run_main(cli: Cli) -> Result<()> {
    // The TUI takes over the whole terminal (alt buffer + raw mode).
    // Any line tracing emits to stderr while it's running scrolls the
    // alt buffer up by a row, breaking the rendered layout — most
    // visibly as the screen "moving up by one" each time the wrapped
    // CLI subprocess spawns or the first stream event arrives. So when
    // we're about to enter the TUI, route tracing into the sink writer
    // (logs are dropped). Headless / `--print` / subcommand modes keep
    // the default stderr writer so operators still see them.
    let is_interactive_tui = !cli.print && cli.command.is_none();
    let env_filter =
        tracing_subscriber::EnvFilter::from_default_env().add_directive("code-cli=info".parse()?);
    if is_interactive_tui {
        tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_writer(std::io::sink)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    }

    // The install subcommand runs before provider setup.
    if matches!(cli.command, Some(Commands::Install)) {
        return install::run_install().await;
    }
    if let Err(message) = validate_cli_usage(&cli) {
        eprintln!("Error: {message}");
        std::process::exit(1);
    }

    let is_interactive = !cli.print && cli.command.is_none();

    let mut config = if AppConfig::config_exists() {
        AppConfig::load()
    } else if is_interactive {
        code_cli_core::setup::run_setup_wizard()?
    } else {
        eprintln!("Error: No configuration found.");
        eprintln!("Run 'code-cli' interactively first to set up your provider.");
        std::process::exit(1);
    };

    if let Some(provider_name) = &cli.provider
        && let Err(message) = apply_provider_override(&mut config, provider_name)
    {
        eprintln!("Error: {message}");
        std::process::exit(1);
    }

    let provider_name = config.default_provider_name().to_string();

    let user_specified_model = cli.model.clone();
    if let Some(model) = &user_specified_model {
        config.default_provider_entry_mut().model = model.clone();
    }

    // Provider creation follows the configured provider mode.
    let provider: Arc<dyn code_cli_provider::LlmProvider> =
        code_cli_core::provider_factory::create_provider_from_config_checked(
            &config,
            &provider_name,
        )
        .await?;

    // Initialize user/project support directories.
    let cwd = std::env::current_dir()?;
    let _ = code_cli_core::init::init_user_dir();
    if let Ok(true) = code_cli_core::init::init_project_dir(&cwd) {
        eprintln!("  Created .code-cli/ in {}", cwd.display());
    }
    let session_id = uuid::Uuid::new_v4().to_string();
    let task_store = TaskStore::new(&cwd, &session_id);
    let _ = task_store.load().await;

    // LSP server configs from config file
    let lsp_configs: Vec<LspServerConfig> = config
        .lsp_servers()
        .values()
        .map(|lsp| LspServerConfig {
            command: lsp.command.clone(),
            args: lsp.args.clone(),
            extensions: lsp.extensions.clone(),
            root_dir: cwd.clone(),
        })
        .collect();
    let lsp_manager = LspManager::new(lsp_configs);
    let pw_state = PlanWorktreeState::new();

    let graph_handle = Arc::new(GraphHandle::new(cwd.clone()));

    // Kick off background LSP-backed call-graph enrichment on a cloned manager
    // so `build_tool_registry` keeps full ownership of `lsp_manager`. Toggled
    // via `CODE_CLI_GRAPH_LSP_CALLS=off`. Failure is logged but never fatal —
    // the graph still serves M1+M2 edges without `Calls` enrichment.
    //
    // `CODE_CLI_SKIP_LSP=1` is a coarser opt-out for users who want the
    // fastest possible startup (e.g. dashboard-only sessions): it skips
    // the call-graph enrichment task entirely. Tools that hit the LSP
    // directly still work — only the eager enrichment is gated.
    if !env_truthy("CODE_CLI_SKIP_LSP") {
        spawn_lsp_calls_enrichment(graph_handle.clone(), lsp_manager.clone());
    } else {
        tracing::info!("CODE_CLI_SKIP_LSP=1 — skipping LSP call-graph enrichment");
    }

    let mut registry = build_tool_registry(task_store, lsp_manager, pw_state, graph_handle.clone());
    let mcp_runtime = Arc::new(McpRuntime::new());

    // Load MCP servers from config; connect every server in parallel so
    // startup time is the slowest single server, not the sum of all servers.
    //
    // `CODE_CLI_SKIP_MCP=1` opts out entirely. Useful when the user only
    // cares about the dashboard chat path (which often does not need
    // user-installed MCP tools) and wants startup to be sub-second.
    let skip_mcp = env_truthy("CODE_CLI_SKIP_MCP");
    if skip_mcp && !config.mcp.is_empty() {
        tracing::info!(
            "CODE_CLI_SKIP_MCP=1 — skipping {} MCP server connection(s)",
            config.mcp.len()
        );
    }
    if !skip_mcp && !config.mcp.is_empty() {
        let connect_futures = config.mcp.iter().map(|(name, mcp_config)| {
            let runtime_config = mcp_config_to_runtime_config(mcp_config, &cwd);
            let name = name.clone();
            let mcp_runtime = mcp_runtime.clone();
            let registry = &registry;
            async move {
                let result = mcp_runtime
                    .connect_server(&name, &runtime_config, registry)
                    .await;
                (name, result)
            }
        });
        let results = futures::future::join_all(connect_futures).await;

        for (name, result) in results {
            match result {
                Ok(report) => {
                    tracing::info!(
                        "MCP server '{}' connected ({} tools)",
                        name,
                        report.tool_count
                    );
                }
                Err(e) => {
                    tracing::warn!("Failed to connect MCP server '{}': {}", name, e);
                }
            }
        }
    }

    // AgentTool reads the shared runtime so provider/model changes take effect.
    let agent_runtime = AgentRuntime::new(
        provider.clone(),
        config.default_provider_entry().model.clone(),
    );
    registry.register(AgentTool::new(agent_runtime.clone()));

    let registry = Arc::new(registry);

    // Install the in-process ACP bridge so the pen-pwa dashboard
    // (`/ai/acp?command=code-cli`) skips spawning a fresh code-cli binary
    // for every dashboard message — the WS handler instead drives the
    // existing `Engine` directly. Saves the per-message child-process
    // boot (~150-500 ms on Windows) and reuses engine state across
    // follow-up turns within a single WebSocket session.
    code_cli_pen_server::install_acp_handler(Arc::new(CodeCliAcpFactory {
        config: config.clone(),
        provider: provider.clone(),
        registry: registry.clone(),
        agent_runtime: agent_runtime.clone(),
        graph_handle: graph_handle.clone(),
        cwd: cwd.clone(),
        cached_session: tokio::sync::Mutex::new(None),
    }));

    match cli.command {
        Some(Commands::Install) => unreachable!(),
        #[cfg(feature = "tauri")]
        Some(Commands::PenShell { .. }) => unreachable!(),
        Some(Commands::Exec(exec)) => {
            let request = resolve_exec_request(exec, &cwd)?;
            run_print_mode(
                request.prompt,
                cli.images,
                provider,
                registry,
                &config,
                agent_runtime,
                graph_handle,
                cli.auto_approve,
                cli.output_format.as_str(),
                &provider_name,
                request.session_policy,
            )
            .await
        }
        Some(Commands::Serve {
            host,
            port,
            auth_token,
        }) => {
            let auth_token = auth_token.or_else(|| std::env::var("CODE_CLI_AUTH_TOKEN").ok());
            println!("Starting code-cli API server on {}:{}...", host, port);
            code_cli_server::run(
                host,
                port,
                provider,
                provider_name,
                registry,
                config,
                agent_runtime,
                auth_token,
            )
            .await
        }

        None => {
            if cli.print {
                run_print_mode(
                    cli.prompt,
                    cli.images,
                    provider,
                    registry,
                    &config,
                    agent_runtime,
                    graph_handle,
                    cli.auto_approve,
                    cli.output_format.as_str(),
                    &provider_name,
                    HeadlessSessionPolicy::OneShot,
                )
                .await
            } else {
                code_cli_tui::run(
                    provider,
                    registry,
                    config,
                    agent_runtime,
                    mcp_runtime,
                    cli.auto_approve,
                )
                .await
            }
        }
    }
}
