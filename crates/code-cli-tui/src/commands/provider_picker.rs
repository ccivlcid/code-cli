//! Grouped provider picker layout: API rows, CLI rows, and status hints.
//!
//! Each selectable row encodes the chosen `(provider_id, mode)` pair in
//! `PickerItem.value` as `"<provider>:<mode>"`.

use crate::PickerItem;
use crate::app::App;

const SECTION_API: &str = "--- API --------------------------";
const SECTION_CLI: &str = "--- CLI --------------------------";

pub(crate) fn build_provider_picker_items(app: &App) -> Vec<PickerItem> {
    let mut items = vec![
        separator(SECTION_API),
        api_row(app, "anthropic", "Claude (Anthropic API)"),
        api_row(app, "openai", "OpenAI (ChatGPT API)"),
        api_row(app, "gemini", "Google (Gemini API)"),
        api_row(app, "custom", "Custom / Local Endpoint"),
    ];
    items.extend([
        separator(SECTION_CLI),
        cli_row(app, "anthropic", "claude", "Claude Code"),
        cli_row(app, "openai", "codex", "Codex"),
        cli_row(app, "gemini", "gemini", "Gemini CLI"),
        cli_row(app, "cursor", "agent", "Cursor (agent CLI)"),
    ]);
    items
}

/// Default selection: the first non-separator row matching the current
/// (provider, mode). If no exact match, fall back to the first selectable row.
pub(super) fn default_selection_index(app: &App, items: &[PickerItem]) -> usize {
    let active_value = active_value(app);
    items
        .iter()
        .position(|item| !item.is_separator && item.value == active_value)
        .unwrap_or_else(|| {
            items
                .iter()
                .position(|item| !item.is_separator)
                .unwrap_or(0)
        })
}

fn active_value(app: &App) -> String {
    let provider = app.provider_name.as_str();
    active_picker_value(provider, app.config.provider.get(provider))
}

fn active_picker_value(
    provider: &str,
    entry: Option<&code_cli_core::config::ProviderEntry>,
) -> String {
    let mode = entry.map(|entry| entry.mode.as_str()).unwrap_or("cli");
    format!("{}:{}", provider, mode)
}

fn separator(label: &'static str) -> PickerItem {
    PickerItem {
        label: label.to_string(),
        value: String::new(),
        hint: String::new(),
        is_separator: true,
    }
}

fn api_row(app: &App, provider: &str, label: &str) -> PickerItem {
    let entry = app.config.provider.get(provider).cloned();
    let key_status = api_key_status_hint(provider, entry.as_ref());
    let caps = api_capabilities(provider);
    let active_marker = if is_active(app, provider, "api") {
        " * current"
    } else {
        ""
    };
    PickerItem {
        label: format!("[{}] {label}", caps.badge()),
        value: format!("{provider}:api"),
        hint: format!(
            "{key_status}; {}{active_marker}",
            caps.runtime.description()
        ),
        is_separator: false,
    }
}

fn cli_row(app: &App, provider: &str, binary: &str, label: &str) -> PickerItem {
    let installed = check_cli_installed(binary);
    let active_marker = if is_active(app, provider, "cli") {
        " * current"
    } else {
        ""
    };
    let install_hint = if installed {
        "installed"
    } else {
        "not installed"
    };
    let caps = code_cli_provider::ProviderCapabilities::wrap_cli();
    PickerItem {
        label: format!("[{}] {label}", caps.badge()),
        value: format!("{provider}:cli"),
        hint: format!(
            "{install_hint}; {}{active_marker}",
            caps.runtime.description()
        ),
        is_separator: false,
    }
}

fn api_capabilities(provider: &str) -> code_cli_provider::ProviderCapabilities {
    if provider == "custom" {
        code_cli_provider::ProviderCapabilities::custom_api()
    } else {
        code_cli_provider::ProviderCapabilities::native_api(provider)
    }
}

fn is_active(app: &App, provider: &str, mode: &str) -> bool {
    if app.provider_name != provider {
        return false;
    }
    app.config
        .provider
        .get(provider)
        .map(|e| e.mode == mode)
        .unwrap_or(false)
}

/// Three-tier hint: saved key > env var resolves > nothing yet.
fn api_key_status_hint(
    provider: &str,
    entry: Option<&code_cli_core::config::ProviderEntry>,
) -> String {
    let Some(entry) = entry else {
        if code_cli_core::auth::is_optional_key_provider(provider) {
            return "(key optional)".to_string();
        }
        return "no key".to_string();
    };
    if entry.api_key.as_deref().is_some_and(|k| !k.is_empty()) {
        return "key set".to_string();
    }
    if let Some(env_name) = entry.api_key_env.as_deref()
        && std::env::var(env_name).is_ok_and(|v| !v.is_empty())
    {
        return format!("key via ${env_name}");
    }
    if code_cli_core::auth::is_optional_key_provider(provider) {
        return "(key optional)".to_string();
    }
    "no key".to_string()
}

fn check_cli_installed(binary: &str) -> bool {
    if binary.is_empty() {
        return false;
    }
    let cmd = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    std::process::Command::new(cmd)
        .arg(binary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Decode `"<provider>:<mode>"` from a picker row's `value`. Returns
/// `(provider_id, Some(mode))` for the colon form; for legacy single-id
/// values returns `(value, None)` so the caller can keep the existing mode.
pub(crate) fn parse_picker_value(value: &str) -> (&str, Option<&str>) {
    match value.split_once(':') {
        Some((id, mode)) => (id, Some(mode)),
        None => (value, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_picker_value_handles_colon_form() {
        assert_eq!(
            parse_picker_value("anthropic:api"),
            ("anthropic", Some("api"))
        );
        assert_eq!(parse_picker_value("cursor:cli"), ("cursor", Some("cli")));
    }

    #[test]
    fn parse_picker_value_handles_legacy_single_id() {
        assert_eq!(parse_picker_value("anthropic"), ("anthropic", None));
        assert_eq!(parse_picker_value(""), ("", None));
    }

    #[test]
    fn active_picker_value_keeps_custom_endpoint_on_custom_row() {
        let mut entry = code_cli_core::config::ProviderEntry::default_for("custom");
        entry.mode = "api".to_string();
        entry.base_url = Some("http://localhost:11434".to_string());

        assert_eq!(active_picker_value("custom", Some(&entry)), "custom:api");
    }

    #[test]
    fn api_capabilities_label_custom_endpoint_separately() {
        assert_eq!(api_capabilities("openai").badge(), "NATIVE");
        assert_eq!(api_capabilities("custom").badge(), "CUSTOM");
    }
}
