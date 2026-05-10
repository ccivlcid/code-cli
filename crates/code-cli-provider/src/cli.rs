//! Managed-CLI provider tree.
//!
//! [`CliProvider`] runs an external CLI (claude, codex, gemini, cursor's
//! `agent`) as a child process and translates its stream-json output into
//! [`StreamEvent`]s. Per-vendor knowledge: argument shape, prompt mode,
//! permission flags, model-specific token caps, and stream-json parsing
//! lives in `cli/<vendor>/`. Shared process plumbing (spawn, line decode,
//! parser dispatch) lives in [`runtime`], [`command`], [`config`], and
//! [`parser`].

use async_trait::async_trait;

use crate::traits::{LlmProvider, StreamResult};
use crate::types::{
    ApiMessage, CompletionRequest, ContentBlock, ProviderCapabilities, ProviderError, Role,
};

mod claude;
mod codex;
mod command;
mod config;
mod cursor;
mod fallback;
mod gemini;
mod parser;
mod prompt_file;
mod runtime;
mod telemetry;
mod telemetry_value;

#[cfg(test)]
mod tests;

pub use command::detect_cli;

use config::CliConfig;
use runtime::spawn_cli_stream;

const CLI_MIN_INPUT_TOKENS: usize = 1_024;
/// Per-block byte cap for tool_result entries when flattening prior turns
/// into the WRAP CLI prompt. Wrapped CLIs do not re-execute tools, so the
/// full output is informational at best; capping at 4 KB head/tail keeps
/// every prior turn visible instead of letting one Bash log evict the rest
/// of the conversation when the global prompt budget runs out.
const WRAP_CLI_TOOL_RESULT_MAX_BYTES: usize = 4_096;
/// Per-block byte cap for tool_use input arguments. Long Edit payloads
/// dominate without adding context value once the result has already been
/// produced.
const WRAP_CLI_TOOL_USE_INPUT_MAX_BYTES: usize = 1_024;

/// Runs a managed agent CLI as a child process.
///
/// Each CLI owns its authentication flow, so code-cli only needs to build a
/// prompt, spawn the binary, and translate stream-json output into provider
/// events.
pub struct CliProvider {
    binary: String,
    provider_name: String,
}

impl CliProvider {
    pub fn new(binary: String, provider_name: String) -> Self {
        // Best-effort GC of prompt-via-file artifacts older than 24h. Done
        // at construction time so a fresh code-cli session inherits a tidy
        // `~/.code-cli/.tmp/`. Cheap; no-op when the directory is missing or
        // empty.
        prompt_file::cleanup_old_prompt_files(60 * 60 * 24);
        Self {
            binary,
            provider_name,
        }
    }

    pub fn claude() -> Self {
        Self::new("claude".to_string(), "anthropic".to_string())
    }

    pub fn codex() -> Self {
        Self::new("codex".to_string(), "openai".to_string())
    }

    pub fn gemini() -> Self {
        Self::new("gemini".to_string(), "gemini".to_string())
    }

    pub fn cursor() -> Self {
        Self::new("agent".to_string(), "cursor".to_string())
    }

    pub fn for_provider(name: &str) -> Option<Self> {
        match name {
            "anthropic" => Some(Self::claude()),
            "openai" => Some(Self::codex()),
            "gemini" => Some(Self::gemini()),
            "cursor" => Some(Self::cursor()),
            _ => None,
        }
    }

    pub fn binary(&self) -> &str {
        &self.binary
    }

    fn cli_config(&self) -> CliConfig {
        cli_config(&self.binary)
    }

    fn build_prompt(request: &CompletionRequest, input_budget_tokens: usize) -> String {
        let Some((current_idx, current_prompt)) = latest_user_prompt(request) else {
            return String::new();
        };
        let current_tokens = estimate_text_tokens(&current_prompt);
        let context_budget_tokens = input_budget_tokens
            .saturating_sub(current_tokens)
            .saturating_sub(512)
            .max(CLI_MIN_INPUT_TOKENS);
        let context =
            conversation_context_before(&request.messages[..current_idx], context_budget_tokens);
        if context.is_empty() {
            return current_prompt;
        }
        format!(
            "Conversation context from this code-cli session:\n\
             {context}\n\n\
             Current user request:\n\
             {current_prompt}"
        )
    }

    #[cfg(test)]
    fn build_cli_prompt(config: &CliConfig, request: &CompletionRequest) -> String {
        Self::build_cli_prompt_for_window(config, request, config.context_window).0
    }

    /// In-band marker that lets a hidden-submit prompt (currently
    /// `/pen-edit` only) opt out of the code-cli `[System: ...]` prefix
    /// that this provider would otherwise prepend. Without the bypass,
    /// every `/pen-edit` first turn ships ~10–30 KB of code-cli skill
    /// catalog + memory + project context to the wrapped CLI, which the
    /// CLI then forwards to the API on top of *its own* baseline system
    /// prompt — TTFT on cold cache routinely measured at 60–90 s. The
    /// pen-edit user prompt is fully self-contained (RPC patterns,
    /// element whitelist, completion phases), so the code-cli prefix is
    /// pure latency tax for that flow.
    ///
    /// The marker is an HTML-comment sentinel so it stays harmless if it
    /// ever leaks into a context window unstripped — the model treats it
    /// as a no-op comment instead of trying to interpret it.
    pub(super) const BYPASS_SYSTEM_PROMPT_MARKER: &'static str =
        "<!--CODE_CLI_CLI_BYPASS_SYSTEM_PROMPT-->";

    /// Build the final string sent to the CLI subprocess. Returns the
    /// prompt and a `low_effort` hint — `true` when the bypass marker
    /// was present (currently set only by `/pen-edit`), so callers
    /// can pass the hint to `build_args` and let vendors that expose
    /// a reasoning/effort flag turn it down for that call.
    fn build_cli_prompt_for_window(
        config: &CliConfig,
        request: &CompletionRequest,
        context_window: u32,
    ) -> (String, bool) {
        let input_budget_tokens = active_cli_input_budget(context_window, request.max_tokens);
        let user_prompt = Self::build_prompt(request, input_budget_tokens);
        let (user_prompt, bypass_system) = Self::strip_bypass_marker(&user_prompt);
        let prompt =
            if bypass_system || !config.include_system_prompt || request.system_prompt.is_empty() {
                user_prompt
            } else {
                format!("[System: {}]\n\n{}", request.system_prompt, user_prompt)
            };
        let trimmed = trim_text_to_token_budget(prompt, input_budget_tokens);
        (trimmed, bypass_system)
    }

    /// Detect and remove the bypass marker. Uses `replace` over `strip_prefix`
    /// because [`build_prompt`] may wrap the marker inside a "Conversation
    /// context from this code-cli session: ... Current user request: ..."
    /// envelope when prior turns exist, so the marker won't always sit at
    /// byte 0. Returns `(cleaned_prompt, true)` when the marker was present
    /// in any position, `(prompt, false)` otherwise.
    fn strip_bypass_marker(prompt: &str) -> (String, bool) {
        if !prompt.contains(Self::BYPASS_SYSTEM_PROMPT_MARKER) {
            return (prompt.to_string(), false);
        }
        let cleaned = prompt
            .replace(Self::BYPASS_SYSTEM_PROMPT_MARKER, "")
            .trim_start()
            .to_string();
        (cleaned, true)
    }
}

#[async_trait]
impl LlmProvider for CliProvider {
    fn name(&self) -> &str {
        &self.provider_name
    }

    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError> {
        let config = self.cli_config();
        let (prompt, low_effort) = Self::build_cli_prompt_for_window(
            &config,
            &request,
            self.context_window(&request.model),
        );
        let mut args = (config.build_args)(&request.model, &prompt, low_effort);
        apply_permission_args(&self.binary, &request.permission_mode, &mut args);
        spawn_cli_stream(&self.binary, &config, prompt, args, request.cwd.as_deref())
    }

    fn context_window(&self, model: &str) -> u32 {
        context_window(&self.binary, model)
    }

    fn max_output_tokens(&self, model: &str) -> u32 {
        max_output_tokens(&self.binary, model)
    }

    fn is_managed_agent(&self) -> bool {
        true
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::wrap_cli()
    }

    fn estimate_packed_prompt_tokens(
        &self,
        messages: &[ApiMessage],
        system_prompt: &str,
        model: &str,
    ) -> Option<usize> {
        let request = CompletionRequest {
            model: model.to_string(),
            messages: messages.to_vec(),
            system_prompt: system_prompt.to_string(),
            tools: Vec::new(),
            max_tokens: self.max_output_tokens(model),
            temperature: None,
            permission_mode: "default".to_string(),
            cwd: None,
        };
        let config = self.cli_config();
        let (prompt, _low_effort) =
            Self::build_cli_prompt_for_window(&config, &request, self.context_window(model));
        Some(estimate_text_tokens(&prompt))
    }
}

fn latest_user_prompt(request: &CompletionRequest) -> Option<(usize, String)> {
    request
        .messages
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, msg)| msg.role == Role::User)
        .find_map(|(idx, msg)| {
            let flattened = flatten_blocks_for_cli(&msg.content);
            (!flattened.is_empty()).then_some((idx, flattened))
        })
}

fn conversation_context_before(
    messages: &[crate::types::ApiMessage],
    budget_tokens: usize,
) -> String {
    let entries = messages
        .iter()
        .filter_map(format_context_message)
        .collect::<Vec<_>>();
    trim_text_to_token_budget(entries.join("\n\n"), budget_tokens)
}

fn format_context_message(message: &crate::types::ApiMessage) -> Option<String> {
    let content = flatten_blocks_for_cli(&message.content);
    if content.is_empty() {
        return None;
    }
    let role = match message.role {
        Role::User => "User",
        Role::Assistant => "Assistant",
    };
    Some(format!("{role}: {}", normalize_whitespace(&content)))
}

fn flatten_blocks_for_cli(blocks: &[ContentBlock]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in blocks {
        match block {
            ContentBlock::Text { text } => parts.push(text.clone()),
            ContentBlock::Image { source } => {
                let raw_bytes = source.data.len().saturating_mul(3) / 4;
                parts.push(format!(
                    "[image: {}, {} bytes; vision not supported via CLI]",
                    source.media_type, raw_bytes
                ));
            }
            ContentBlock::ToolUse { name, input, .. } => {
                parts.push(compact_tool_use(name, input));
            }
            ContentBlock::ToolResult {
                content, is_error, ..
            } => {
                parts.push(compact_tool_result(content, *is_error));
            }
        }
    }
    parts
        .into_iter()
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn compact_tool_use(name: &str, input: &serde_json::Value) -> String {
    let raw = input.to_string();
    if raw.len() <= WRAP_CLI_TOOL_USE_INPUT_MAX_BYTES {
        return format!("[tool call: {name} {raw}]");
    }
    let head = utf8_prefix(&raw, WRAP_CLI_TOOL_USE_INPUT_MAX_BYTES);
    let omitted = raw.len().saturating_sub(head.len());
    format!("[tool call: {name} {head}…(+{omitted} bytes)]")
}

fn compact_tool_result(content: &str, is_error: bool) -> String {
    let status = if is_error { "error" } else { "result" };
    if content.len() <= WRAP_CLI_TOOL_RESULT_MAX_BYTES {
        return format!("[tool {status}: {content}]");
    }
    let half = WRAP_CLI_TOOL_RESULT_MAX_BYTES / 2;
    let head = utf8_prefix(content, half);
    let tail = utf8_suffix(
        content,
        WRAP_CLI_TOOL_RESULT_MAX_BYTES.saturating_sub(head.len()),
    );
    let omitted = content
        .len()
        .saturating_sub(head.len())
        .saturating_sub(tail.len());
    format!("[tool {status}: {head}\n…[{omitted} bytes omitted]…\n{tail}]")
}

fn utf8_prefix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn utf8_suffix(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut start = text.len().saturating_sub(max_bytes);
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn active_cli_input_budget(context_window: u32, max_output_tokens: u32) -> usize {
    let provider_input = (context_window as usize)
        .saturating_sub(max_output_tokens as usize)
        .max(CLI_MIN_INPUT_TOKENS);
    // When the user hasn't pinned a mode, default to the model's native
    // input window. The WRAP CLI is the source of truth for context here;
    // capping at code-cli's 64k default would silently truncate prompts
    // that a 200k Sonnet or 1M Opus could comfortably hold.
    crate::context_overrides::active_input_cap_tokens()
        .unwrap_or(provider_input)
        .min(provider_input)
        .max(CLI_MIN_INPUT_TOKENS)
}

fn trim_text_to_token_budget(text: String, budget_tokens: usize) -> String {
    if estimate_text_tokens(&text) <= budget_tokens {
        return text;
    }

    let marker = "\n\n[Middle context truncated to fit code-cli CLI context budget]\n\n";
    let marker_tokens = estimate_text_tokens(marker);
    if budget_tokens <= marker_tokens.saturating_add(64) {
        return suffix_within_token_budget(&text, budget_tokens);
    }

    let total_chars = text.chars().count();
    let mut low = 0usize;
    let mut high = total_chars;
    while low < high {
        let keep_chars = low.saturating_add(high).saturating_add(1) / 2;
        let candidate = middle_truncated_candidate(&text, marker, keep_chars);
        if estimate_text_tokens(&candidate) <= budget_tokens {
            low = keep_chars;
        } else {
            high = keep_chars.saturating_sub(1);
        }
    }

    let candidate = middle_truncated_candidate(&text, marker, low);
    if estimate_text_tokens(&candidate) <= budget_tokens {
        candidate
    } else {
        suffix_within_token_budget(&text, budget_tokens)
    }
}

fn middle_truncated_candidate(text: &str, marker: &str, keep_chars: usize) -> String {
    let head_chars = keep_chars / 4;
    let tail_chars = keep_chars.saturating_sub(head_chars);
    let head = text.chars().take(head_chars).collect::<String>();
    let total_chars = text.chars().count();
    let tail = text
        .chars()
        .skip(total_chars.saturating_sub(tail_chars))
        .collect::<String>();
    format!("{head}{marker}{tail}")
}

fn suffix_within_token_budget(text: &str, budget_tokens: usize) -> String {
    let total_chars = text.chars().count();
    let mut low = 0usize;
    let mut high = total_chars;
    while low < high {
        let keep_chars = low.saturating_add(high).saturating_add(1) / 2;
        let suffix = text
            .chars()
            .skip(total_chars.saturating_sub(keep_chars))
            .collect::<String>();
        if estimate_text_tokens(&suffix) <= budget_tokens {
            low = keep_chars;
        } else {
            high = keep_chars.saturating_sub(1);
        }
    }
    text.chars()
        .skip(total_chars.saturating_sub(low))
        .collect::<String>()
}

fn estimate_text_tokens(text: &str) -> usize {
    crate::token_estimator::estimate_text_tokens(text)
}

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// Per-vendor dispatchers
// Routes the binary name to its vendor module. Adding a new managed CLI
// means: drop in a `cli/<name>/` folder and add a match arm here.

pub(in crate::cli) fn cli_config(binary: &str) -> CliConfig {
    match binary {
        "claude" => claude::config(),
        "codex" => codex::config(),
        "gemini" => gemini::config(),
        "agent" => cursor::config(),
        _ => fallback::config(),
    }
}

pub(in crate::cli) fn apply_permission_args(
    binary: &str,
    permission_mode: &str,
    args: &mut Vec<String>,
) {
    match binary {
        "claude" => claude::apply_permission_args(permission_mode, args),
        "codex" => codex::apply_permission_args(permission_mode, args),
        _ => {}
    }
}

pub(in crate::cli) fn context_window(binary: &str, model: &str) -> u32 {
    match binary {
        "claude" => claude::context_window(model),
        "codex" => codex::context_window(model),
        _ => cli_config(binary).context_window,
    }
}

pub(in crate::cli) fn max_output_tokens(binary: &str, model: &str) -> u32 {
    match binary {
        "claude" => claude::max_output_tokens(model),
        "codex" => codex::max_output_tokens(model),
        _ => cli_config(binary).max_output,
    }
}
