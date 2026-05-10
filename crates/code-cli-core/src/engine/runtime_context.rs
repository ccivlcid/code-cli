//! Per-turn system prompt augmentation: graph context injection and the
//! "you are running through provider X" runtime mode hint. Kept out of the
//! main engine module so the graph budget constants and the runtime mode
//! string live close together.

use super::Engine;
use super::helpers::append_mention_context;

impl Engine {
    /// Build system prompt with per-turn context injected from the user message.
    ///
    /// Two branches:
    /// 1. Kill-switch off (`CODE_CLI_GRAPH_INJECTION=off`): no context injection.
    /// 2. Graph ready: `Graph::format_for_prompt` → `[Graph Context]` header.
    ///    Cold turn (graph still building): emit nothing — zero filesystem I/O,
    ///    graph will be ready within 1-2 s on the background build.
    pub(super) fn build_prompt_with_context(&self, user_input: &str) -> String {
        /// Total char budget per turn (~2000 tokens at ~4 chars/token).
        const GRAPH_BUDGET_CHARS: usize = 8000;
        /// Minimum chars reserved for code nodes when both kinds match.
        const GRAPH_CODE_FLOOR: usize = 2000;

        let mut prompt = self.system_prompt.clone();
        let runtime_section = self.provider_runtime_section();
        prompt += runtime_section;

        // Snapshot cwd; fall back to process cwd on lock contention.
        let cwd = self
            .tool_ctx
            .try_read()
            .map(|ctx| ctx.cwd.clone())
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default());

        if self.graph_injection_enabled
            && let Some(graph) = self.graph.try_get_ready()
        {
            let kw = graph.extract_keywords(user_input);
            if !kw.is_empty() {
                prompt.push_str(&graph.format_for_prompt(
                    &kw,
                    GRAPH_BUDGET_CHARS,
                    GRAPH_CODE_FLOOR,
                    true,
                ));
            }
        }
        // Cold turn (graph not ready) or kill-switch off: no injection.

        append_mention_context(&mut prompt, user_input, &cwd);
        prompt
    }

    fn provider_runtime_section(&self) -> &'static str {
        if self.provider.is_managed_agent() {
            "\n\n# Provider Runtime\n\n\
             This turn is running through a managed external CLI backend. \
             Claude/Codex/Gemini CLI may execute its own internal tools, but it does not receive code-cli's native tool registry. \
             code-cli still owns cwd, permission preflight, skills, hooks, and MCP configuration. \
             This is a coarse safety boundary, not a full code-cli-native sandbox: external CLI internal file, shell, MCP, or plugin calls are governed by that CLI. \
             Do not claim that code-cli per-tool permissions or hooks wrapped an external CLI internal action unless code-cli emitted the corresponding native tool event. \
             For code-cli skills, hooks, or MCP setup, edit the code-cli files directly instead of invoking external plugin managers.\n"
        } else {
            "\n\n# Provider Runtime\n\n\
             This turn is running through a code-cli API provider. \
             Use the native code-cli tools supplied in this request. \
             Registered MCP server tools are exposed through the code-cli tool list and should be called as normal tools when relevant. \
             code-cli executes tool calls, permission checks, hooks, and MCP calls inside its own turn loop.\n"
        }
    }
}
