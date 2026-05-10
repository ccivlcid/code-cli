//! Slash commands for provider selection.

use super::provider_picker::{
    build_provider_picker_items, default_selection_index, parse_picker_value,
};
use crate::*;

pub(super) fn cmd_provider(app: &mut App, arg: &str) {
    if arg.is_empty() {
        open_provider_picker(app);
        return;
    }

    let Some((provider_id, requested_mode)) = normalize_provider_arg(arg) else {
        app.push_system_msg(unknown_provider_message(arg, app.lang()));
        return;
    };
    let value = match requested_mode {
        Some(mode) => format!("{provider_id}:{mode}"),
        None => provider_id.to_string(),
    };
    let label = labeled_for_change(app, provider_id, requested_mode);
    apply_provider_change(app, value, label);
}

fn open_provider_picker(app: &mut App) {
    let items = build_provider_picker_items(app);
    let selected = default_selection_index(app, &items);
    app.overlays.picker = Some(Picker {
        title: i18n::t("picker.provider", app.lang()).to_string(),
        scroll: 0,
        filter: String::new(),
        items,
        selected,
        action: PickerAction::ChangeProvider,
    });
}

fn labeled_for_change(app: &App, provider_id: &str, mode: Option<&str>) -> String {
    let resolved_mode = mode.unwrap_or_else(|| current_mode_for(app, provider_id));
    label_for(provider_id, resolved_mode)
}

fn current_mode_for<'a>(app: &'a App, provider: &str) -> &'a str {
    app.config
        .provider
        .get(provider)
        .map(|e| e.mode.as_str())
        .unwrap_or("cli")
}

fn label_for(provider: &str, mode: &str) -> String {
    match (provider, mode) {
        ("anthropic", "cli") => "Claude Code".to_string(),
        ("anthropic", _) => "Claude (Anthropic API)".to_string(),
        ("openai", "cli") => "Codex".to_string(),
        ("openai", _) => "OpenAI (ChatGPT API)".to_string(),
        ("gemini", "cli") => "Gemini CLI".to_string(),
        ("gemini", _) => "Google (Gemini API)".to_string(),
        ("cursor", _) => "Cursor (agent CLI)".to_string(),
        ("custom", _) => "Custom / Local Endpoint".to_string(),
        _ => provider.to_string(),
    }
}

#[cfg(test)]
fn provider_choices() -> Vec<(&'static str, String)> {
    vec![
        ("anthropic", "Anthropic / Claude".to_string()),
        ("openai", "OpenAI / ChatGPT".to_string()),
        ("gemini", "Google / Gemini".to_string()),
        ("cursor", "Cursor".to_string()),
        ("custom", "Custom / Local Endpoint".to_string()),
    ]
}

/// Parse a `/provider <arg>` argument into `(provider_id, optional_mode)`.
///
/// Suffix forms (`-api`, `-cli`) lock the mode at switch time, mirroring the
/// picker rows. A bare alias (`claude`, `chatgpt`, ...) keeps whatever mode is
/// already saved in config.toml.
fn normalize_provider_arg(arg: &str) -> Option<(&'static str, Option<&'static str>)> {
    let normalized = arg.trim().to_ascii_lowercase();
    let (head, mode) = match normalized.rsplit_once('-') {
        Some((head, "api")) => (head.to_string(), Some("api")),
        Some((head, "cli")) => (head.to_string(), Some("cli")),
        _ => (normalized, None),
    };
    let provider = match head.as_str() {
        "anthropic" | "claude" => "anthropic",
        "claudecode" | "claude_code" => return Some(("anthropic", Some("cli"))),
        "openai" | "codex" | "chatgpt" | "gpt" => "openai",
        "gemini" | "google" => "gemini",
        "cursor" | "agent" => "cursor",
        "custom" | "glm" => "custom",
        _ => return None,
    };
    Some((provider, mode))
}

fn unknown_provider_message(arg: &str, lang: &str) -> String {
    format!(
        "{}: {}. {}",
        i18n::t("msg.provider.unknown", lang),
        arg.trim(),
        i18n::t("msg.provider.available", lang),
    )
}

pub(crate) fn apply_provider_change(app: &mut App, value: String, label: String) {
    let (raw_provider_id, requested_mode) = parse_picker_value(&value);
    let provider_id = raw_provider_id.to_string();

    let mut next_config = app.config.clone();
    next_config.provider.default = provider_id.clone();
    {
        let entry = next_config.provider.get_or_create(&provider_id);
        if let Some(mode) = requested_mode {
            entry.mode = mode.to_string();
        }
    }

    if should_capture_custom_endpoint_url(&provider_id, next_config.provider.get(&provider_id)) {
        crate::commands::auth_setup::enter_base_url_capture_mode(app, &provider_id, &label);
        return;
    }
    if needs_api_key_capture(&provider_id, next_config.provider.get(&provider_id)) {
        crate::commands::auth_setup::enter_key_capture_mode(app, &provider_id, &label);
        return;
    }

    let provider = match code_cli_core::provider_factory::create_provider_from_config(
        &next_config,
        &provider_id,
    ) {
        Ok(provider) => provider,
        Err(e) => {
            app.push_system_msg(format!(
                "{} {}: {}",
                i18n::t("msg.provider.change_failed", app.lang()),
                label,
                e
            ));
            return;
        }
    };

    let Some(entry) = next_config.provider.get(&provider_id).cloned() else {
        app.push_system_msg(format!(
            "{}: {}",
            i18n::t("msg.provider.unknown", app.lang()),
            provider_id
        ));
        return;
    };
    app.config = next_config;
    app.engine.set_provider_model(provider, entry.model.clone());
    app.provider_name = provider_id.clone();
    app.provider_mode = entry.mode.clone();
    crate::sync_runtime_status_state(app);
    if let Some(cron) = &app.cron {
        cron.update_provider_model(app.engine.provider.clone(), app.engine.model.clone());
    }
    persist_config(app);
    refresh_welcome_message(app);
    app.messages.push(ChatMessage {
        role: "system".to_string(),
        content: format!(
            "\u{2713} {}: {} ({})",
            i18n::t("msg.provider_changed", app.lang()),
            label,
            provider_runtime_label(&provider_id, &entry)
        ),
    });
    follow_up_for_api_mode(app, &entry, &label);
}

/// After switching providers, decide whether to prompt for an API key (no
/// credentials available) or fetch the model list immediately (key present).
/// CLI providers skip both — they own their own auth and model routing.
fn follow_up_for_api_mode(
    app: &mut App,
    entry: &code_cli_core::config::ProviderEntry,
    label: &str,
) {
    if entry.mode != "api" {
        return;
    }
    let provider = app.provider_name.clone();
    if api_key_already_resolvable(&provider, entry) {
        crate::commands::model_discovery::spawn_model_fetch(app, provider);
        return;
    }
    crate::commands::auth_setup::enter_key_capture_mode(app, &provider, label);
}

/// Have we already got a usable key for this provider?
///
/// Returns `true` only when an env-var or saved `api_key` resolves. For
/// optional-key providers (Custom Endpoint) we still prompt the user the first time
/// so they can enter a key if their endpoint needs one — they can
/// press Enter on an empty input to skip.
fn api_key_already_resolvable(
    _provider: &str,
    entry: &code_cli_core::config::ProviderEntry,
) -> bool {
    code_cli_core::auth::resolve_api_key(entry).is_some()
}

fn should_capture_custom_endpoint_url(
    provider: &str,
    entry: Option<&code_cli_core::config::ProviderEntry>,
) -> bool {
    provider == "custom" && entry.is_some_and(|entry| entry.mode == "api")
}

fn needs_api_key_capture(
    _provider: &str,
    entry: Option<&code_cli_core::config::ProviderEntry>,
) -> bool {
    entry.is_some_and(|entry| entry.mode == "api" && !api_key_already_resolvable("", entry))
}

fn provider_runtime_label(provider: &str, entry: &code_cli_core::config::ProviderEntry) -> String {
    let caps = if entry.mode == "cli" {
        code_cli_provider::ProviderCapabilities::wrap_cli()
    } else if provider == "custom" {
        code_cli_provider::ProviderCapabilities::custom_api()
    } else {
        code_cli_provider::ProviderCapabilities::native_api(provider)
    };
    format!("{} - {}", caps.badge(), caps.runtime.description())
}

fn persist_config(app: &mut App) {
    match app.config.save() {
        Ok(()) => {
            app.toast = Some(Toast::new(
                i18n::t("msg.settings_saved", app.lang()).to_string(),
                std::time::Duration::from_secs(2),
            ));
        }
        Err(e) => {
            app.push_system_msg(format!(
                "{}: {}",
                i18n::t("msg.settings_save_failed", app.lang()),
                e
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_arg_accepts_ids_and_aliases() {
        assert_eq!(
            normalize_provider_arg("anthropic"),
            Some(("anthropic", None))
        );
        assert_eq!(
            normalize_provider_arg(" Claude "),
            Some(("anthropic", None))
        );
        assert_eq!(normalize_provider_arg("codex"), Some(("openai", None)));
        assert_eq!(normalize_provider_arg("chatgpt"), Some(("openai", None)));
        assert_eq!(normalize_provider_arg("GPT"), Some(("openai", None)));
        assert_eq!(normalize_provider_arg("google"), Some(("gemini", None)));
        assert_eq!(normalize_provider_arg("CUSTOM"), Some(("custom", None)));
        assert_eq!(normalize_provider_arg("glm"), Some(("custom", None)));
    }

    #[test]
    fn provider_arg_locks_mode_via_suffix() {
        assert_eq!(
            normalize_provider_arg("claude-api"),
            Some(("anthropic", Some("api")))
        );
        assert_eq!(
            normalize_provider_arg("chatgpt-api"),
            Some(("openai", Some("api")))
        );
        assert_eq!(
            normalize_provider_arg("google-cli"),
            Some(("gemini", Some("cli")))
        );
        assert_eq!(
            normalize_provider_arg("ClaudeCode"),
            Some(("anthropic", Some("cli")))
        );
    }

    #[test]
    fn provider_arg_rejects_unknown_values() {
        assert_eq!(normalize_provider_arg(""), None);
        assert_eq!(normalize_provider_arg("unknown"), None);
        assert_eq!(normalize_provider_arg("open ai"), None);
    }

    #[test]
    fn unknown_provider_message_lists_aliases() {
        let message = unknown_provider_message("foo", "en");

        assert!(message.contains("foo"));
        assert!(message.contains("claude/anthropic"));
        assert!(message.contains("chatgpt/openai"));
        assert!(message.contains("custom/glm"));
    }

    #[test]
    fn provider_list_includes_custom_as_local_endpoint() {
        let labels: Vec<_> = provider_choices().into_iter().map(|(id, _)| id).collect();

        assert!(labels.contains(&"custom"));
    }

    #[test]
    fn custom_api_prompts_for_url_before_provider_creation() {
        let mut entry = code_cli_core::config::ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.base_url = None;

        assert!(should_capture_custom_endpoint_url("custom", Some(&entry)));

        entry.base_url = Some("http://localhost:8000/v1".to_string());
        assert!(should_capture_custom_endpoint_url("custom", Some(&entry)));
        assert!(!should_capture_custom_endpoint_url("openai", Some(&entry)));
    }

    #[test]
    fn api_mode_without_key_prompts_before_provider_creation() {
        let mut entry = code_cli_core::config::ProviderEntry::default_for("anthropic");
        entry.mode = "api".to_string();
        entry.api_key = None;
        entry.api_key_env = None;

        assert!(needs_api_key_capture("anthropic", Some(&entry)));

        entry.api_key = Some("sk-test-key-12345".to_string());
        assert!(!needs_api_key_capture("anthropic", Some(&entry)));
    }

    #[test]
    fn openai_and_google_api_modes_prompt_for_missing_keys() {
        for provider in ["openai", "gemini"] {
            let mut entry = code_cli_core::config::ProviderEntry::default_for(provider);
            entry.mode = "api".to_string();
            entry.api_key = None;
            entry.api_key_env = None;

            assert!(needs_api_key_capture(provider, Some(&entry)));

            entry.mode = "cli".to_string();
            assert!(!needs_api_key_capture(provider, Some(&entry)));
        }
    }

    #[test]
    fn provider_runtime_label_distinguishes_native_custom_and_wrap() {
        let mut openai = code_cli_core::config::ProviderEntry::default_for("openai");
        openai.mode = "api".to_string();
        assert!(provider_runtime_label("openai", &openai).contains("NATIVE"));

        let custom = code_cli_core::config::ProviderEntry::default_for("custom");
        assert!(provider_runtime_label("custom", &custom).contains("CUSTOM"));

        let cli = code_cli_core::config::ProviderEntry::default_for("openai");
        assert!(provider_runtime_label("openai", &cli).contains("WRAP"));
    }
}
