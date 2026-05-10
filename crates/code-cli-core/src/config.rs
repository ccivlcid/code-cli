use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// MCP server configuration (stdio transport).
///
/// Compatible with Claude Code / Cursor MCP config shapes:
/// `command`, `args`, `env`, `cwd`. `timeoutSecs` is code-cli-specific to
/// override the default 30s request timeout for slow servers (sequential
/// thinkers, large filesystem scans, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Environment variables forwarded to the child process. Useful for API
    /// keys (`GITHUB_TOKEN`, `OPENAI_API_KEY`, etc.) that the server reads on
    /// startup.
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Working directory for the child process. Defaults to the code-cli cwd
    /// when omitted.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Per-server request timeout in seconds. Defaults to 30.
    #[serde(default = "default_mcp_timeout_secs")]
    pub timeout_secs: u64,
    /// Transparently respawn the server when a tool call fails because the
    /// child has died. Defaults to `false` so opt-in is explicit; set to
    /// `true` for unattended/long-running daemons that should self-heal.
    #[serde(default)]
    pub auto_restart: bool,
}

fn default_mcp_timeout_secs() -> u64 {
    30
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            command: String::new(),
            args: Vec::new(),
            env: HashMap::new(),
            cwd: None,
            timeout_secs: default_mcp_timeout_secs(),
            auto_restart: false,
        }
    }
}

/// LSP server configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LspServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
}

/// Top-level application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub provider: ProviderConfig,
    pub tui: TuiConfig,
    #[serde(default)]
    pub workflow: WorkflowConfig,
    /// MCP servers keyed by server name
    #[serde(default)]
    pub mcp: HashMap<String, McpServerConfig>,
    /// LSP servers keyed by server name
    #[serde(default)]
    pub lsp: HashMap<String, LspServerConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkflowConfig {
    #[serde(default)]
    pub plan_pipeline: PlanPipelineConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanPipelineConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub design_provider: String,
    #[serde(default)]
    pub design_provider_mode: String,
    #[serde(default)]
    pub design_model: String,
    #[serde(default)]
    pub development_provider: String,
    #[serde(default)]
    pub development_provider_mode: String,
    #[serde(default)]
    pub development_model: String,
    #[serde(default = "default_auto_run_development")]
    pub auto_run_development: bool,
}

fn default_auto_run_development() -> bool {
    true
}

impl Default for PlanPipelineConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            design_provider: String::new(),
            design_provider_mode: String::new(),
            design_model: String::new(),
            development_provider: String::new(),
            development_provider_mode: String::new(),
            development_model: String::new(),
            auto_run_development: default_auto_run_development(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Default provider name.
    pub default: String,

    /// Anthropic (Claude)
    pub anthropic: ProviderEntry,

    /// OpenAI (GPT, Codex)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openai: Option<ProviderEntry>,

    /// Google Gemini
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gemini: Option<ProviderEntry>,

    /// Cursor
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<ProviderEntry>,

    /// Custom Endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<ProviderEntry>,
}

/// Per-provider settings.
///
/// API key resolution priority: `api_key` > the env var named by `api_key_env`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderEntry {
    /// Connection mode: `"cli"` (spawn an external CLI tool) or `"api"`
    /// (call the HTTP API directly).
    #[serde(default = "default_mode")]
    pub mode: String,

    /// Name of the env var that holds the API key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,

    /// Direct API key (lower priority than the env var).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,

    /// Model in use.
    pub model: String,

    /// Custom Endpoint base URL (model gateway, vLLM, LM Studio, etc.).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,

    /// Optional context-window override for custom/OpenAI-compatible endpoints.
    /// Useful for local gateways whose model name is unknown to code-cli.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,

    /// Optional max-output override for custom/OpenAI-compatible endpoints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u32>,

    /// Wire field used for output-token reservation in OpenAI-compatible APIs.
    /// Supported values: `max_completion_tokens`, `max_tokens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens_field: Option<String>,
}

fn default_mode() -> String {
    "cli".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuiConfig {
    pub theme: String,
    pub vim_mode: bool,
    #[serde(default = "default_language")]
    pub language: String,
    /// Animated mascot shown at the bottom of the side panel.
    /// Recognized values: cat, owl, crab, dog, hamster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pet: Option<String>,
}

fn default_language() -> String {
    "en".to_string()
}

/// List of supported provider names.
pub const KNOWN_PROVIDERS: &[&str] = &["anthropic", "openai", "gemini", "cursor", "custom"];

impl ProviderConfig {
    /// Look up a provider entry by name.
    pub fn get(&self, name: &str) -> Option<&ProviderEntry> {
        match name {
            "anthropic" => Some(&self.anthropic),
            "openai" => self.openai.as_ref(),
            "gemini" => self.gemini.as_ref(),
            "cursor" => self.cursor.as_ref(),
            "custom" => self.custom.as_ref(),
            _ => None,
        }
    }

    /// Look up a provider entry by name (mutable).
    pub fn get_mut(&mut self, name: &str) -> Option<&mut ProviderEntry> {
        match name {
            "anthropic" => Some(&mut self.anthropic),
            "openai" => self.openai.as_mut(),
            "gemini" => self.gemini.as_mut(),
            "cursor" => self.cursor.as_mut(),
            "custom" => self.custom.as_mut(),
            _ => None,
        }
    }

    /// Return the entry, creating it with defaults if absent.
    pub fn get_or_create(&mut self, name: &str) -> &mut ProviderEntry {
        match name {
            "anthropic" => &mut self.anthropic,
            "openai" => self
                .openai
                .get_or_insert_with(|| ProviderEntry::default_for("openai")),
            "gemini" => self
                .gemini
                .get_or_insert_with(|| ProviderEntry::default_for("gemini")),
            "cursor" => self
                .cursor
                .get_or_insert_with(|| ProviderEntry::default_for("cursor")),
            "custom" => self
                .custom
                .get_or_insert_with(|| ProviderEntry::default_for("custom")),
            _ => &mut self.anthropic,
        }
    }

    /// List of configured provider names.
    pub fn configured_providers(&self) -> Vec<&str> {
        let mut list = vec!["anthropic"];
        if self.openai.is_some() {
            list.push("openai");
        }
        if self.gemini.is_some() {
            list.push("gemini");
        }
        if self.cursor.is_some() {
            list.push("cursor");
        }
        if self.custom.is_some() {
            list.push("custom");
        }
        list
    }
}

impl ProviderEntry {
    /// Build the default settings for a given provider.
    pub fn default_for(provider: &str) -> Self {
        match provider {
            "anthropic" => Self {
                mode: "cli".to_string(),
                api_key_env: Some("ANTHROPIC_API_KEY".to_string()),
                api_key: None,
                model: "claude-sonnet-4-6".to_string(),
                base_url: None,
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
            "openai" => Self {
                mode: "cli".to_string(),
                api_key_env: Some("OPENAI_API_KEY".to_string()),
                api_key: None,
                model: String::new(),
                base_url: None,
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
            "gemini" => Self {
                mode: "cli".to_string(),
                api_key_env: Some("GEMINI_API_KEY".to_string()),
                api_key: None,
                model: "gemini-3.1-pro-preview".to_string(),
                base_url: None,
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
            "cursor" => Self {
                mode: "cli".to_string(),
                api_key_env: Some("CURSOR_API_KEY".to_string()),
                api_key: None,
                model: "cursor".to_string(),
                base_url: Some("https://api.cursor.com/v1".to_string()),
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
            "custom" => Self {
                mode: "api".to_string(),
                api_key_env: Some("CUSTOM_API_KEY".to_string()),
                api_key: None,
                model: String::new(),
                base_url: None,
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
            _ => Self {
                mode: "cli".to_string(),
                api_key_env: None,
                api_key: None,
                model: String::new(),
                base_url: None,
                context_window: None,
                max_output_tokens: None,
                max_tokens_field: None,
            },
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            provider: ProviderConfig {
                default: "anthropic".to_string(),
                anthropic: ProviderEntry::default_for("anthropic"),
                openai: None,
                gemini: None,
                cursor: None,
                custom: None,
            },
            tui: TuiConfig {
                theme: "dark".to_string(),
                vim_mode: false,
                language: "en".to_string(),
                pet: None,
            },
            workflow: WorkflowConfig::default(),
            mcp: HashMap::new(),
            lsp: HashMap::new(),
        }
    }
}

impl AppConfig {
    /// Load config from disk, falling back to defaults.
    pub fn load() -> Self {
        let config_path = Self::config_path();

        if let Some(path) = &config_path
            && path.exists()
            && let Ok(content) = std::fs::read_to_string(path)
        {
            let content = migrate_legacy_provider_config(&content);
            match toml::from_str(&content) {
                Ok(config) => return config,
                Err(e) => {
                    tracing::warn!("Config parse error (using defaults): {}", e);
                }
            }
        }

        Self::default()
    }

    /// Save config to disk.
    pub fn save(&self) -> anyhow::Result<()> {
        let config_dir = dirs::home_dir()
            .map(|h| h.join(".code-cli"))
            .ok_or_else(|| anyhow::anyhow!("Cannot find home directory"))?;

        std::fs::create_dir_all(&config_dir)?;
        let config_path = config_dir.join("config.toml");
        let content = toml::to_string_pretty(self)?;
        std::fs::write(&config_path, &content)?;

        // Restrict permissions so only the owner can read the config file,
        // which may contain plaintext API keys.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&config_path, perms)?;
        }
        // Windows: config is in the user's home directory (~/.code-cli/config.toml).
        // File-level ACL restriction is not applied here; rely on OS-level user directory
        // permissions for protection.

        tracing::info!("Config saved to {}", config_path.display());
        Ok(())
    }

    /// Return the config file path.
    pub fn config_path() -> Option<std::path::PathBuf> {
        dirs::home_dir().map(|h| h.join(".code-cli").join("config.toml"))
    }

    /// Check whether the config file exists.
    pub fn config_exists() -> bool {
        Self::config_path().map(|p| p.exists()).unwrap_or(false)
    }

    /// Return the selected provider entry.
    pub fn default_provider_entry(&self) -> &ProviderEntry {
        self.provider
            .get(&self.provider.default)
            .unwrap_or(&self.provider.anthropic)
    }

    /// Return the selected provider entry mutably.
    pub fn default_provider_entry_mut(&mut self) -> &mut ProviderEntry {
        let default = self.provider.default.clone();
        self.provider.get_or_create(&default)
    }

    /// Return the selected provider name.
    pub fn default_provider_name(&self) -> &str {
        &self.provider.default
    }

    pub fn lsp_servers(&self) -> &HashMap<String, LspServerConfig> {
        &self.lsp
    }
}

fn migrate_legacy_provider_config(content: &str) -> String {
    let Ok(mut value) = content.parse::<toml::Value>() else {
        return content.to_string();
    };
    let Some(provider) = value
        .get_mut("provider")
        .and_then(toml::Value::as_table_mut)
    else {
        return content.to_string();
    };

    let default_was_ollama = provider
        .get("default")
        .and_then(toml::Value::as_str)
        .is_some_and(|name| name == "ollama");
    if default_was_ollama {
        provider.insert(
            "default".to_string(),
            toml::Value::String("custom".to_string()),
        );
    }

    let legacy_ollama = provider.remove("ollama");
    if provider.get("custom").is_none()
        && let Some(mut entry) = legacy_ollama
    {
        ensure_legacy_ollama_base_url(&mut entry);
        provider.insert("custom".to_string(), entry);
    } else if default_was_ollama && provider.get("custom").is_none() {
        provider.insert(
            "custom".to_string(),
            toml::Value::try_from(legacy_custom_endpoint_entry())
                .unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new())),
        );
    }

    toml::to_string(&value).unwrap_or_else(|_| content.to_string())
}

fn ensure_legacy_ollama_base_url(entry: &mut toml::Value) {
    let Some(table) = entry.as_table_mut() else {
        return;
    };
    table
        .entry("base_url".to_string())
        .or_insert_with(|| toml::Value::String("http://localhost:11434".to_string()));
}

fn legacy_custom_endpoint_entry() -> ProviderEntry {
    ProviderEntry {
        mode: "api".to_string(),
        api_key_env: Some("CUSTOM_API_KEY".to_string()),
        api_key: None,
        model: String::new(),
        base_url: Some("http://localhost:11434".to_string()),
        context_window: None,
        max_output_tokens: None,
        max_tokens_field: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_ollama_default_to_custom() {
        let migrated = migrate_legacy_provider_config(
            r#"
[provider]
default = "ollama"

[provider.anthropic]
mode = "cli"
model = "claude-sonnet-4-6"

[provider.ollama]
mode = "api"
model = "qwen2.5-coder"
base_url = "http://localhost:11434"

[tui]
theme = "dark"
vim_mode = false
language = "en"
"#,
        );
        let config: AppConfig = toml::from_str(&migrated).unwrap();

        assert_eq!(config.provider.default, "custom");
        let custom = config.provider.custom.unwrap();
        assert_eq!(custom.model, "qwen2.5-coder");
        assert_eq!(custom.base_url.as_deref(), Some("http://localhost:11434"));
    }
}
