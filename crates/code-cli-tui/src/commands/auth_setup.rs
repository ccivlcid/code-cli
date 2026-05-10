//! Inline API key capture flow for the `/provider` picker.
//!
//! When the user picks an API-mode provider whose credentials are missing,
//! we don't open a separate slash command — we **borrow the chat input bar**
//! for one keystroke. `enter_key_capture_mode` pushes a guidance message and
//! sets `App::pending_api_key`. The next Enter press in the input bar runs
//! through `handle_api_key_input` instead of the normal slash-command /
//! engine-submit path (see `event/keys/normal.rs::normal_submit`).
//!
//! After a valid key is captured we persist it, switch the provider to API
//! mode if needed, recreate the provider, and hand off to
//! [`crate::commands::model_discovery`] to fetch the live model list.

use crate::*;

/// Active "next message will be the API key" state.
///
/// Set on entry to the capture flow, cleared by either a successful capture or
/// an explicit cancel (Esc).
pub(crate) struct PendingApiKey {
    pub provider: String,
    pub label: String,
    /// `true` when pressing Enter on an empty input
    /// is a valid "skip — I have no key" answer.
    pub allow_empty: bool,
}

/// Active "next message will be the endpoint base URL" state.
pub(crate) struct PendingBaseUrl {
    pub provider: String,
    pub label: String,
    pub current_url: Option<String>,
}

pub(crate) fn enter_base_url_capture_mode(app: &mut App, provider: &str, label: &str) {
    let current_url = app
        .config
        .provider
        .get(provider)
        .and_then(|entry| entry.base_url.clone());
    app.input_set(current_url.clone().unwrap_or_default());
    app.pending_base_url = Some(PendingBaseUrl {
        provider: provider.to_string(),
        label: label.to_string(),
        current_url,
    });
}

/// Opens the API-key modal and switches the provider entry to `mode = "api"`
/// when the entered key is applied.
pub(crate) fn enter_key_capture_mode(app: &mut App, provider: &str, label: &str) {
    // Custom Endpoint may run without a key; everything else needs one.
    let allow_empty = code_cli_core::auth::is_optional_key_provider(provider);
    app.input_clear();
    app.pending_api_key = Some(PendingApiKey {
        provider: provider.to_string(),
        label: label.to_string(),
        allow_empty,
    });
}

/// Cancel an in-flight key capture (Esc handler).
pub(crate) fn cancel_key_capture(app: &mut App) -> bool {
    if app.pending_api_key.take().is_some() {
        app.push_system_msg("\u{2715} API key entry cancelled.".to_string());
        return true;
    }
    false
}

pub(crate) fn cancel_base_url_capture(app: &mut App) -> bool {
    if app.pending_base_url.take().is_some() {
        app.push_system_msg("\u{2715} Base URL entry cancelled.".to_string());
        return true;
    }
    false
}

pub(crate) fn handle_base_url_input(app: &mut App, input: &str) -> bool {
    let Some(pending) = app.pending_base_url.take() else {
        return false;
    };
    let trimmed = input.trim().trim_end_matches('/');
    if let Err(e) = validate_base_url(trimmed) {
        app.push_system_msg(format!("Invalid base URL: {}. Try again or press Esc.", e));
        app.pending_base_url = Some(pending);
        return true;
    }

    let mut next_config = app.config.clone();
    next_config.provider.default = pending.provider.clone();
    {
        let entry = next_config.provider.get_or_create(&pending.provider);
        entry.mode = "api".to_string();
        entry.base_url = Some(trimmed.to_string());
    }
    app.config = next_config;
    if let Err(e) = app.config.save() {
        app.push_system_msg(format!("Failed to save base URL: {}", e));
        return true;
    }
    app.push_system_msg(format!("\u{2713} Base URL saved for {}.", pending.label));
    enter_key_capture_mode(app, &pending.provider, &pending.label);
    true
}

/// Consume the user's typed input as the API key for the captured provider.
///
/// Returns `true` if `input` was claimed by this flow (the caller MUST NOT
/// fall through to slash-command parsing or engine submit).
pub(crate) fn handle_api_key_input(app: &mut App, input: &str) -> bool {
    let Some(pending) = app.pending_api_key.take() else {
        return false;
    };
    let trimmed = input.trim();

    if trimmed.is_empty() {
        if pending.allow_empty {
            apply_key(app, &pending, None);
            return true;
        }
        app.push_system_msg(format!(
            "API key empty. Paste a key, or press Esc to cancel. Provider: {}",
            pending.label
        ));
        // Re-arm capture mode so the user can retry without re-running /provider.
        app.pending_api_key = Some(pending);
        return true;
    }

    if let Err(e) = code_cli_core::auth::validate_api_key(trimmed) {
        app.push_system_msg(format!("Invalid key: {}. Try again or press Esc.", e));
        app.pending_api_key = Some(pending);
        return true;
    }

    apply_key(app, &pending, Some(trimmed.to_string()));
    true
}

fn apply_key(app: &mut App, pending: &PendingApiKey, key: Option<String>) {
    let existing_key_resolves = app
        .config
        .provider
        .get(&pending.provider)
        .is_some_and(|entry| code_cli_core::auth::resolve_api_key(entry).is_some());
    let mut next_config = app.config.clone();
    next_config.provider.default = pending.provider.clone();
    {
        let entry = next_config.provider.get_or_create(&pending.provider);
        entry.mode = "api".to_string();
        if let Some(key) = &key {
            entry.api_key = Some(key.clone());
        }
    }
    if let Err(e) = persist_and_switch(app, next_config, &pending.provider) {
        app.push_system_msg(format!("Failed to apply API key: {}", e));
        return;
    }

    let status = match &key {
        Some(k) => format!(
            "\u{2713} API key saved for {} ({} chars). Fetching available models...",
            pending.label,
            k.len()
        ),
        None if existing_key_resolves => format!(
            "\u{2713} {} configured with existing API key. Fetching available models...",
            pending.label
        ),
        None => format!(
            "\u{2713} {} configured without an API key. Fetching available models...",
            pending.label
        ),
    };
    app.push_system_msg(status);

    crate::commands::model_discovery::spawn_model_fetch(app, pending.provider.clone());
}

fn persist_and_switch(
    app: &mut App,
    next_config: code_cli_core::config::AppConfig,
    provider: &str,
) -> anyhow::Result<()> {
    let arc = code_cli_core::provider_factory::create_provider_from_config(&next_config, provider)?;
    let entry = next_config
        .provider
        .get(provider)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("provider entry missing after edit"))?;
    app.config = next_config;
    app.engine.set_provider_model(arc, entry.model.clone());
    app.provider_name = provider.to_string();
    app.provider_mode = entry.mode.clone();
    crate::sync_runtime_status_state(app);
    if let Some(cron) = &app.cron {
        cron.update_provider_model(app.engine.provider.clone(), app.engine.model.clone());
    }
    app.config.save()?;
    Ok(())
}

fn validate_base_url(url: &str) -> Result<(), &'static str> {
    if url.is_empty() {
        return Err("base URL is required");
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("must start with http:// or https://");
    }
    if url.contains(char::is_whitespace) {
        return Err("must not contain whitespace");
    }
    Ok(())
}
