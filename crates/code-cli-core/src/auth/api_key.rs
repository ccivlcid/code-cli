use crate::config::ProviderEntry;

use super::oauth::{credentials_path, load_oauth_credentials};

#[derive(Debug, Clone)]
pub enum ApiKeySource {
    EnvVar(String),
    ConfigFile,
    ClaudeCli,
    UserInput,
}

impl std::fmt::Display for ApiKeySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EnvVar(name) => write!(f, "environment variable ({})", name),
            Self::ConfigFile => write!(f, "config file"),
            Self::ClaudeCli => write!(f, "Claude CLI credentials"),
            Self::UserInput => write!(f, "user input"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedKey {
    pub key: String,
    pub source: ApiKeySource,
}

pub fn resolve_api_key(provider_entry: &ProviderEntry) -> Option<ResolvedKey> {
    if let Some(env_name) = &provider_entry.api_key_env
        && let Ok(key) = std::env::var(env_name)
        && !key.is_empty()
    {
        return Some(ResolvedKey {
            key,
            source: ApiKeySource::EnvVar(env_name.clone()),
        });
    }

    if let Some(key) = &provider_entry.api_key
        && !key.is_empty()
    {
        return Some(ResolvedKey {
            key: key.clone(),
            source: ApiKeySource::ConfigFile,
        });
    }

    read_claude_cli_api_key().map(|key| ResolvedKey {
        key,
        source: ApiKeySource::ClaudeCli,
    })
}

pub(super) fn read_claude_cli_api_key() -> Option<String> {
    let path = credentials_path()?;
    let content = std::fs::read_to_string(&path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;

    if let Some(key) = json.get("primaryApiKey").and_then(|v| v.as_str())
        && !key.is_empty()
    {
        tracing::debug!("Found primaryApiKey in Claude CLI credentials");
        return Some(key.to_string());
    }

    if load_oauth_credentials().is_ok() {
        tracing::debug!(
            "Claude CLI has OAuth credentials but they cannot be used as a message API key. \
             Only primaryApiKey is supported for inference."
        );
    }

    None
}

pub fn has_claude_cli_oauth_only() -> bool {
    let Some(path) = credentials_path() else {
        return false;
    };
    let Ok(content) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else {
        return false;
    };

    let has_primary = json
        .get("primaryApiKey")
        .and_then(|v| v.as_str())
        .is_some_and(|k| !k.is_empty());
    let has_oauth = load_oauth_credentials().is_ok();

    !has_primary && has_oauth
}
