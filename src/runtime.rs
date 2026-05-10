//! Runtime helpers used during `run_main` startup: tool registry assembly,
//! background graph enrichment, image-content packaging, and MCP config
//! translation.

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use code_cli_index::GraphHandle;
use code_cli_tools::GraphQueryTool;
use code_cli_tools::ToolRegistry;
use code_cli_tools::ask_user::AskUserTool;
use code_cli_tools::ast_edit::AstEditTool;
use code_cli_tools::bash::BashTool;
use code_cli_tools::file_edit::FileEditTool;
use code_cli_tools::file_read::FileReadTool;
use code_cli_tools::file_write::FileWriteTool;
use code_cli_tools::git::GitTool;
use code_cli_tools::glob::GlobTool;
use code_cli_tools::grep::GrepTool;
use code_cli_tools::lsp::{LspManager, LspTool};
use code_cli_tools::mcp_runtime::McpServerRuntimeConfig;
use code_cli_tools::pen::{PenHandle, PenTool};
use code_cli_tools::plan_worktree::{
    EnterPlanModeTool, EnterWorktreeTool, ExitPlanModeTool, ExitWorktreeTool, PlanWorktreeState,
};
use code_cli_tools::task::{TaskCreateTool, TaskGetTool, TaskListTool, TaskStore, TaskUpdateTool};
use code_cli_tools::web_fetch::WebFetchTool;
use code_cli_tools::web_search::WebSearchTool;

/// Spawn a background task that asks the configured LSP servers for callers of
/// every function in the graph, then attaches `Relation::Calls` edges via
/// [`GraphHandle::enrich_with_calls`].
///
/// No-op when `CODE_CLI_GRAPH_LSP_CALLS=off`. Failures are logged at warn-level
/// but never bubble up — the graph still serves M1+M2 edges without `Calls`.
/// Lazy by design: the LSP server is not booted until the first reference
/// query inside `enrich_calls`, so projects with no Rust files (and no
/// `[lsp.*]` config) pay zero cost.
pub(crate) fn spawn_lsp_calls_enrichment(graph: Arc<GraphHandle>, lsp_manager: LspManager) {
    let disabled = std::env::var("CODE_CLI_GRAPH_LSP_CALLS")
        .map(|v| v.eq_ignore_ascii_case("off"))
        .unwrap_or(false);
    if disabled {
        tracing::debug!("CODE_CLI_GRAPH_LSP_CALLS=off — skipping call-graph enrichment");
        return;
    }
    tokio::spawn(async move {
        let provider = code_cli_tools::lsp_references::LspReferenceProvider::into_arc(lsp_manager);
        match graph.enrich_with_calls(provider).await {
            Ok(0) => tracing::debug!("Graph: LSP enrichment produced no new Calls edges"),
            Ok(n) => tracing::info!("Graph: enriched {n} Calls edges from LSP"),
            Err(e) => tracing::warn!("Graph: LSP enrichment failed: {e}"),
        }
    });
}

/// Build the tool registry.
pub(crate) fn build_tool_registry(
    task_store: TaskStore,
    lsp_manager: LspManager,
    pw_state: PlanWorktreeState,
    graph_handle: Arc<GraphHandle>,
) -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    registry.register(BashTool);
    registry.register(FileReadTool);
    registry.register(FileWriteTool);
    registry.register(FileEditTool);
    registry.register(AstEditTool);
    registry.register(GrepTool);
    registry.register(GlobTool);
    registry.register(GitTool);
    registry.register(WebFetchTool);
    registry.register(WebSearchTool);
    registry.register(AskUserTool);
    registry.register(TaskCreateTool::new(task_store.clone()));
    registry.register(TaskGetTool::new(task_store.clone()));
    registry.register(TaskListTool::new(task_store.clone()));
    registry.register(TaskUpdateTool::new(task_store));
    registry.register(LspTool::new(lsp_manager));
    registry.register(EnterPlanModeTool::new(pw_state.clone()));
    registry.register(ExitPlanModeTool::new(pw_state.clone()));
    registry.register(EnterWorktreeTool::new(pw_state.clone()));
    registry.register(ExitWorktreeTool::new(pw_state));
    registry.register(GraphQueryTool::new(graph_handle));
    // Pen drives the bundled pen-pwa dashboard. The pen-server is
    // started lazily on first action; using the shared singleton means
    // the slash command's pre-warm and the model's first Pen action
    // resolve through the same OnceCell, so the bind happens once.
    registry.register(PenTool::new(PenHandle::shared()));
    registry
}

/// Build a `[image..., text]` content list from `--image` paths plus the
/// prompt. Images are loaded from disk and base64-encoded; the file
/// extension determines the media type (PNG/JPG/GIF/WEBP only).
///
/// The text block is appended last so the model sees images first, then
/// the user's instruction — same convention Anthropic and OpenAI document.
pub(crate) fn build_content_with_images(
    prompt: &str,
    paths: &[std::path::PathBuf],
) -> Result<Vec<code_cli_provider::ContentBlock>> {
    use base64::Engine as _;
    use code_cli_provider::ContentBlock;
    let mut blocks: Vec<ContentBlock> = Vec::with_capacity(paths.len() + 1);
    for p in paths {
        let media_type = guess_image_media_type(p).ok_or_else(|| {
            anyhow::anyhow!(
                "Unsupported image extension for {} (allowed: png, jpg, jpeg, gif, webp)",
                p.display()
            )
        })?;
        let bytes = std::fs::read(p)
            .map_err(|e| anyhow::anyhow!("Failed to read image {}: {}", p.display(), e))?;
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        blocks.push(ContentBlock::image_base64(media_type, data));
    }
    blocks.push(ContentBlock::Text {
        text: prompt.to_string(),
    });
    Ok(blocks)
}

fn guess_image_media_type(path: &std::path::Path) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)?;
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    })
}

/// Translate a config-file [`McpServerConfig`] into the runtime MCP shape.
/// `cwd_fallback` is used when the user did not pin a `cwd` for the server.
pub(crate) fn mcp_config_to_runtime_config(
    cfg: &code_cli_core::config::McpServerConfig,
    cwd_fallback: &Path,
) -> McpServerRuntimeConfig {
    let cwd = cfg
        .cwd
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| cwd_fallback.to_path_buf());
    McpServerRuntimeConfig {
        command: cfg.command.clone(),
        args: cfg.args.clone(),
        env: cfg.env.clone(),
        cwd: Some(cwd),
        timeout_secs: cfg.timeout_secs,
        auto_restart: cfg.auto_restart,
    }
}
