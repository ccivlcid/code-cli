//! Slash commands — model selection.

use crate::*;

const OPENAI_CLI_MODELS: &[(&str, &str)] = &[
    ("", "Codex CLI default"),
    ("gpt-5.5", "GPT-5.5"),
    ("gpt-5.4", "GPT-5.4"),
    ("gpt-5.4-mini", "GPT-5.4 Mini"),
    ("gpt-5.2-codex", "GPT-5.2 Codex"),
    ("gpt-5.2", "GPT-5.2"),
    ("gpt-5.1-codex-max", "GPT-5.1 Codex Max"),
    ("gpt-5.1-codex", "GPT-5.1 Codex"),
    ("gpt-5-codex", "GPT-5 Codex"),
];

const OPENAI_API_MODELS: &[(&str, &str)] = &[
    ("gpt-5.5", "GPT-5.5"),
    ("gpt-5.4", "GPT-5.4"),
    ("gpt-5.4-mini", "GPT-5.4 Mini"),
    ("gpt-5.4-nano", "GPT-5.4 Nano"),
    ("gpt-5.2", "GPT-5.2"),
    ("gpt-5.2-codex", "GPT-5.2 Codex"),
    ("gpt-5.2-chat-latest", "GPT-5.2 Chat"),
    ("gpt-5-mini", "GPT-5 Mini"),
    ("gpt-5-nano", "GPT-5 Nano"),
    ("gpt-4.1", "GPT-4.1"),
];

const ANTHROPIC_MODELS: &[(&str, &str)] = &[
    ("claude-opus-4-7", "Claude Opus 4.7"),
    ("claude-sonnet-4-6", "Claude Sonnet 4.6"),
    ("claude-haiku-4-5", "Claude Haiku 4.5"),
    ("claude-opus-4-6", "Claude Opus 4.6"),
    ("claude-opus-4-1-20250805", "Claude Opus 4.1"),
];

const GEMINI_MODELS: &[(&str, &str)] = &[
    ("gemini-3.1-pro-preview", "Gemini 3.1 Pro Preview"),
    (
        "gemini-3.1-pro-preview-customtools",
        "Gemini 3.1 Pro Custom Tools",
    ),
    ("gemini-3-flash-preview", "Gemini 3 Flash Preview"),
    (
        "gemini-3.1-flash-lite-preview",
        "Gemini 3.1 Flash-Lite Preview",
    ),
    ("gemini-2.5-pro", "Gemini 2.5 Pro"),
    ("gemini-2.5-flash", "Gemini 2.5 Flash"),
    ("gemini-2.5-flash-lite", "Gemini 2.5 Flash-Lite"),
];

const CUSTOM_API_MODELS: &[(&str, &str)] = &[
    ("qwen3:latest", "Qwen 3"),
    ("qwen2.5-coder:latest", "Qwen 2.5 Coder"),
    ("glm4:latest", "GLM 4"),
    ("llama3.3:latest", "Llama 3.3"),
    ("llama3.2:latest", "Llama 3.2"),
    ("llama3.1:latest", "Llama 3.1"),
];

const CURSOR_MODELS: &[(&str, &str)] = &[("auto", "Auto (Cursor-pinned)")];
const MAX_MODEL_NAME_LEN: usize = 128;

pub(super) fn cmd_model(app: &mut App, arg: &str) {
    if arg.is_empty() {
        open_model_picker(app);
    } else {
        let provider = app.provider_name.clone();
        let mode = app.config.default_provider_entry().mode.clone();
        let model = match parse_model_arg(&provider, &mode, arg) {
            Ok(model) => model,
            Err(message) => {
                app.push_system_msg(message);
                return;
            }
        };

        app.config.default_provider_entry_mut().model = model.clone();
        app.engine.set_model(model.clone());
        crate::sync_runtime_status_state(app);
        if let Some(cron) = &app.cron {
            cron.update_provider_model(app.engine.provider.clone(), app.engine.model.clone());
        }
        if let Err(e) = app.config.save() {
            app.push_system_msg(format!(
                "{}: {}",
                i18n::t("msg.settings_save_failed", app.lang()),
                e
            ));
            return;
        }
        refresh_welcome_message(app);
        app.messages.push(ChatMessage {
            role: "system".to_string(),
            content: format!(
                "\u{2713} {}: {}",
                i18n::t("msg.model_changed", app.lang()),
                model_display_name(&model)
            ),
        });
    }
}

/// Opens the model picker, prefilling with `model_list_cache` for the current
/// provider when available. Used by both `/model` (no args) and the
/// auto-launched picker after a successful `model_discovery` fetch.
pub(crate) fn open_model_picker_with_cache(app: &mut App) {
    open_model_picker(app);
}

fn open_model_picker(app: &mut App) {
    let current = app.config.default_provider_entry().model.clone();
    let provider = app.provider_name.clone();
    let mode = app.config.default_provider_entry().mode.clone();
    let mut models = match app.model_list_cache.get(&provider) {
        Some(cached) if !cached.is_empty() => cached
            .iter()
            .map(|id| (id.clone(), id.clone()))
            .collect::<Vec<_>>(),
        _ => model_choices(&provider, &mode),
    };
    if !current.is_empty() && !models.iter().any(|(id, _)| id == &current) {
        models.insert(0, (current.clone(), format!("Current ({})", current)));
    }
    if models.is_empty() {
        app.push_system_msg(i18n::t("msg.model.no_list", app.lang()).to_string());
        return;
    }
    let selected = models
        .iter()
        .position(|(id, _)| id == &current)
        .unwrap_or(0);
    app.overlays.picker = Some(Picker {
        title: format!(
            "{} ({})",
            i18n::t("picker.model", app.lang()),
            provider_model_title(&provider, &mode)
        ),
        scroll: 0,
        filter: String::new(),
        items: model_picker_items(&models, &current),
        selected,
        action: PickerAction::ChangeModel,
    });
}

fn model_picker_items(models: &[(String, String)], current: &str) -> Vec<PickerItem> {
    models
        .iter()
        .map(|(id, name)| {
            let active = if id == current { " \u{25CF}" } else { "" };
            let hint = if id.is_empty() {
                format!("uses CLI configured model{}", active)
            } else {
                format!("{}{}", id, active)
            };
            PickerItem {
                is_separator: false,
                label: name.to_string(),
                value: id.to_string(),
                hint,
            }
        })
        .collect()
}

pub(crate) fn model_choices(provider: &str, mode: &str) -> Vec<(String, String)> {
    let table: &[(&str, &str)] = match (provider, mode) {
        ("openai", "cli") => OPENAI_CLI_MODELS,
        ("openai", _) => OPENAI_API_MODELS,
        ("anthropic", _) => ANTHROPIC_MODELS,
        ("gemini", _) => GEMINI_MODELS,
        ("custom", _) => CUSTOM_API_MODELS,
        ("cursor", _) => CURSOR_MODELS,
        _ => return Vec::new(),
    };
    table
        .iter()
        .map(|(id, name)| (id.to_string(), name.to_string()))
        .collect()
}

fn provider_model_title(provider: &str, mode: &str) -> String {
    if provider == "openai" && mode == "cli" {
        "OpenAI / Codex CLI".to_string()
    } else if provider == "custom" {
        "Custom Endpoint".to_string()
    } else {
        provider.to_string()
    }
}

fn parse_model_arg(provider: &str, mode: &str, arg: &str) -> Result<String, String> {
    let model = arg.trim();
    if model.eq_ignore_ascii_case("default") && mode == "cli" {
        return Ok(String::new());
    }
    if is_valid_model_name(provider, model) {
        Ok(model.to_string())
    } else {
        Err(invalid_model_message(provider, model))
    }
}

fn is_valid_model_name(provider: &str, model: &str) -> bool {
    !model.is_empty()
        && model.len() <= MAX_MODEL_NAME_LEN
        && model.chars().all(|c| is_allowed_model_char(provider, c))
}

fn is_allowed_model_char(provider: &str, c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '.' | '_' | '-' | ':')
        || (allows_slash_model_ids(provider) && c == '/')
}

fn allows_slash_model_ids(provider: &str) -> bool {
    provider == "custom"
}

fn invalid_model_message(provider: &str, model: &str) -> String {
    let slash_note = if allows_slash_model_ids(provider) {
        ", '/'"
    } else {
        ""
    };
    format!(
        "Invalid model name {:?}. Use 1-{} ASCII letters, numbers, '.', '_', '-', ':'{}.",
        model, MAX_MODEL_NAME_LEN, slash_note
    )
}

fn model_display_name(model: &str) -> &str {
    if model.is_empty() { "default" } else { model }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_arg_accepts_common_model_names() {
        assert_eq!(
            parse_model_arg("openai", "api", "gpt-5.4-mini").unwrap(),
            "gpt-5.4-mini"
        );
        assert_eq!(
            parse_model_arg("anthropic", "api", "claude-opus-4-1-20250805").unwrap(),
            "claude-opus-4-1-20250805"
        );
        assert_eq!(
            parse_model_arg("custom", "api", "qwen2.5-coder:latest").unwrap(),
            "qwen2.5-coder:latest"
        );
        assert_eq!(
            parse_model_arg("custom", "api", "anthropic/claude-sonnet-4.5").unwrap(),
            "anthropic/claude-sonnet-4.5"
        );
    }

    #[test]
    fn model_arg_accepts_cli_default_keyword() {
        assert_eq!(parse_model_arg("openai", "cli", "default").unwrap(), "");
        assert_eq!(model_display_name(""), "default");
    }

    #[test]
    fn model_arg_rejects_invalid_names() {
        let too_long = "a".repeat(MAX_MODEL_NAME_LEN + 1);

        for model in ["", "two words", "gpt\n5", "model/path"] {
            assert!(
                parse_model_arg("openai", "api", model).is_err(),
                "{model:?} should be rejected"
            );
        }
        assert!(parse_model_arg("openai", "api", &too_long).is_err());
    }

    #[test]
    fn custom_api_fallback_models_are_family_neutral() {
        let choices = model_choices("custom", "api");
        let ids = choices
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>();

        assert!(ids.iter().any(|id| id.contains("qwen")));
        assert!(ids.iter().any(|id| id.contains("glm")));
        assert!(ids.iter().any(|id| id.contains("llama")));
        assert!(!ids.contains(&"llama3"));
    }
}
