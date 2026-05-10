use std::sync::Arc;

use anyhow::Result;
use code_cli_provider::api::anthropic::AnthropicProvider;
use code_cli_provider::api::openai::{MaxTokensField, OpenAiProvider};
use code_cli_provider::cli::CliProvider;

use crate::auth;
use crate::config::{AppConfig, ProviderEntry};

const GEMINI_OPENAI_COMPAT_BASE_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/openai";
const CUSTOM_DEFAULT_CONTEXT_WINDOW: u32 = 32_768;
const CUSTOM_DEFAULT_MAX_OUTPUT_TOKENS: u32 = 8_192;

pub fn create_provider_from_config(
    config: &AppConfig,
    provider_name: &str,
) -> Result<Arc<dyn code_cli_provider::LlmProvider>> {
    let entry = provider_entry(config, provider_name)?;
    match entry.mode.as_str() {
        "cli" => create_cli_provider(provider_name),
        "api" => {
            let api_key = resolve_api_key(provider_name, entry)?;
            create_api_provider(provider_name, entry, api_key)
        }
        mode => anyhow::bail!("Unknown mode '{}'. Use 'cli' or 'api'.", mode),
    }
}

pub async fn create_provider_from_config_checked(
    config: &AppConfig,
    provider_name: &str,
) -> Result<Arc<dyn code_cli_provider::LlmProvider>> {
    let entry = provider_entry(config, provider_name)?;
    if entry.mode == "cli" {
        let binary = cli_binary_for(provider_name).ok_or_else(|| {
            anyhow::anyhow!(
                "CLI mode is not supported for provider '{}'.",
                provider_name
            )
        })?;
        if !code_cli_provider::cli::detect_cli(binary).await {
            anyhow::bail!(
                "CLI mode selected but '{}' is not installed.\n  \
                 Install it and run '{} login', or edit ~/.code-cli/config.toml to use API mode.",
                binary,
                binary
            );
        }
    }
    create_provider_from_config(config, provider_name)
}

pub fn cli_binary_for(provider: &str) -> Option<&'static str> {
    match provider {
        "anthropic" => Some("claude"),
        "openai" => Some("codex"),
        "gemini" => Some("gemini"),
        "cursor" => Some("agent"),
        _ => None,
    }
}

fn provider_entry<'a>(config: &'a AppConfig, provider_name: &str) -> Result<&'a ProviderEntry> {
    config
        .provider
        .get(provider_name)
        .ok_or_else(|| anyhow::anyhow!("Unknown provider: {}", provider_name))
}

fn create_cli_provider(provider_name: &str) -> Result<Arc<dyn code_cli_provider::LlmProvider>> {
    let provider = CliProvider::for_provider(provider_name).ok_or_else(|| {
        anyhow::anyhow!(
            "CLI mode is not supported for provider '{}'.",
            provider_name
        )
    })?;
    Ok(Arc::new(provider))
}

fn resolve_api_key(provider_name: &str, entry: &ProviderEntry) -> Result<String> {
    if auth::is_optional_key_provider(provider_name) {
        return Ok(auth::resolve_api_key(entry)
            .map(|resolved| resolved.key)
            .unwrap_or_default());
    }

    let resolved = auth::resolve_api_key(entry).ok_or_else(|| {
        anyhow::anyhow!(
            "API mode selected but no API key found for '{}'.\n  \
             Set {} or add api_key to ~/.code-cli/config.toml",
            provider_name,
            auth::default_env_var(provider_name)
        )
    })?;
    if let Err(e) = auth::validate_api_key(&resolved.key) {
        anyhow::bail!("API key from {} is invalid: {}", resolved.source, e);
    }
    tracing::info!(
        "[{}] API key loaded from {}",
        provider_name,
        resolved.source
    );
    Ok(resolved.key)
}

fn create_api_provider(
    provider_name: &str,
    entry: &ProviderEntry,
    api_key: String,
) -> Result<Arc<dyn code_cli_provider::LlmProvider>> {
    match provider_name {
        "anthropic" => {
            let mut provider = AnthropicProvider::new(api_key);
            if let Some(url) = &entry.base_url {
                provider = provider.with_base_url(url.clone());
            }
            Ok(Arc::new(provider))
        }
        "openai" | "cursor" => {
            let mut provider = OpenAiProvider::new(api_key).with_label(provider_name.to_string());
            if let Some(url) = &entry.base_url {
                provider = provider.with_base_url(url.clone());
            }
            provider = apply_openai_compatible_options(
                provider,
                entry,
                MaxTokensField::MaxCompletionTokens,
            )?;
            Ok(Arc::new(provider))
        }
        "gemini" => {
            let base = entry
                .base_url
                .clone()
                .unwrap_or_else(|| GEMINI_OPENAI_COMPAT_BASE_URL.to_string());
            let provider = OpenAiProvider::new(api_key)
                .with_label("gemini".to_string())
                .with_base_url(base);
            let provider = apply_openai_compatible_options(
                provider,
                entry,
                MaxTokensField::MaxCompletionTokens,
            )?;
            Ok(Arc::new(provider))
        }
        "custom" => {
            let base = entry.base_url.clone().ok_or_else(|| {
                anyhow::anyhow!(
                    "Custom provider requires base_url in config.\n  \
                     Set [provider.custom] base_url in ~/.code-cli/config.toml"
                )
            })?;
            let provider = OpenAiProvider::new(api_key)
                .with_base_url(base)
                .with_label("custom".to_string());
            let provider =
                apply_openai_compatible_options(provider, entry, MaxTokensField::MaxTokens)?
                    .with_token_limits(
                        Some(
                            entry
                                .context_window
                                .unwrap_or(CUSTOM_DEFAULT_CONTEXT_WINDOW),
                        ),
                        Some(
                            entry
                                .max_output_tokens
                                .unwrap_or(CUSTOM_DEFAULT_MAX_OUTPUT_TOKENS),
                        ),
                    );
            Ok(Arc::new(provider))
        }
        _ => anyhow::bail!("Unknown provider: {}", provider_name),
    }
}

fn apply_openai_compatible_options(
    provider: OpenAiProvider,
    entry: &ProviderEntry,
    default_field: MaxTokensField,
) -> Result<OpenAiProvider> {
    let field = match entry.max_tokens_field.as_deref() {
        Some(raw) => MaxTokensField::parse(raw).ok_or_else(|| {
            anyhow::anyhow!(
                "Invalid max_tokens_field '{}'. Use 'max_completion_tokens' or 'max_tokens'.",
                raw
            )
        })?,
        None => default_field,
    };

    Ok(provider
        .with_max_tokens_field(field)
        .with_token_limits(entry.context_window, entry.max_output_tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ProviderConfig, TuiConfig};

    fn test_config(provider: &str, entry: ProviderEntry) -> AppConfig {
        let mut config = AppConfig {
            provider: ProviderConfig {
                default: provider.to_string(),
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
            workflow: Default::default(),
            mcp: Default::default(),
            lsp: Default::default(),
        };
        *config.provider.get_or_create(provider) = entry;
        config
    }

    #[test]
    fn creates_cli_provider_for_cli_mode() {
        let config = test_config("openai", ProviderEntry::default_for("openai"));

        let provider = create_provider_from_config(&config, "openai").unwrap();

        assert_eq!(provider.name(), "openai");
        assert!(provider.is_managed_agent());
        assert_eq!(
            provider.capabilities().runtime,
            code_cli_provider::ProviderRuntime::WrapCli
        );
    }

    #[test]
    fn creates_api_provider_for_api_mode() {
        let mut entry = ProviderEntry::default_for("openai");
        entry.mode = "api".to_string();
        entry.api_key = Some("sk-test-key-12345".to_string());
        let config = test_config("openai", entry);

        let provider = create_provider_from_config(&config, "openai").unwrap();

        assert_eq!(provider.name(), "openai");
        assert!(!provider.is_managed_agent());
        assert_eq!(
            provider.capabilities().runtime,
            code_cli_provider::ProviderRuntime::NativeApi
        );
    }

    #[test]
    fn custom_api_provider_reports_custom_runtime_capability() {
        let mut entry = ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.api_key = Some("local-key".to_string());
        entry.base_url = Some("http://localhost:11434".to_string());
        let config = test_config("custom", entry);

        let provider = create_provider_from_config(&config, "custom").unwrap();

        assert_eq!(provider.name(), "custom");
        assert_eq!(
            provider.capabilities().runtime,
            code_cli_provider::ProviderRuntime::CustomApi
        );
    }

    #[test]
    fn custom_api_provider_uses_conservative_default_limits() {
        let mut entry = ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.api_key = Some("local-key".to_string());
        entry.base_url = Some("http://localhost:11434".to_string());
        let config = test_config("custom", entry);

        let provider = create_provider_from_config(&config, "custom").unwrap();

        assert_eq!(provider.context_window("unknown-local-model"), 32_768);
        assert_eq!(provider.max_output_tokens("unknown-local-model"), 8_192);
    }

    #[test]
    fn custom_api_provider_respects_configured_limits() {
        let mut entry = ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.api_key = Some("local-key".to_string());
        entry.base_url = Some("http://localhost:11434".to_string());
        entry.context_window = Some(65_536);
        entry.max_output_tokens = Some(4_096);
        let config = test_config("custom", entry);

        let provider = create_provider_from_config(&config, "custom").unwrap();

        assert_eq!(provider.context_window("qwen2.5-coder"), 65_536);
        assert_eq!(provider.max_output_tokens("qwen2.5-coder"), 4_096);
    }

    #[test]
    fn rejects_invalid_openai_compatible_max_tokens_field() {
        let mut entry = ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.api_key = Some("local-key".to_string());
        entry.base_url = Some("http://localhost:11434".to_string());
        entry.max_tokens_field = Some("max_new_tokens".to_string());
        let config = test_config("custom", entry);

        let err = match create_provider_from_config(&config, "custom") {
            Ok(_) => panic!("invalid max_tokens_field should fail"),
            Err(err) => err,
        };

        assert!(err.to_string().contains("max_tokens_field"));
    }

    #[test]
    fn rejects_custom_provider_without_base_url() {
        let config = test_config("custom", ProviderEntry::default_for("custom"));

        let err = match create_provider_from_config(&config, "custom") {
            Ok(_) => panic!("custom provider without base_url should fail"),
            Err(err) => err,
        };

        assert!(err.to_string().contains("base_url"));
    }
}
