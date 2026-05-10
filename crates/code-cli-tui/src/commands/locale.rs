//! Slash commands — language and theme.

use crate::*;

const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ko", "\u{D55C}\u{AD6D}\u{C5B4} (Korean)"),
    ("ja", "\u{65E5}\u{672C}\u{8A9E} (Japanese) *"),
    ("zh", "\u{4E2D}\u{6587} (Chinese) *"),
    ("es", "Espa\u{F1}ol (Spanish) *"),
    ("fr", "Fran\u{E7}ais (French) *"),
    ("de", "Deutsch (German) *"),
];

pub(super) fn cmd_language(app: &mut App, arg: &str) {
    if arg.is_empty() {
        open_language_picker(app);
    } else {
        let Some((language, label)) = language_choice(arg) else {
            app.push_system_msg(format!(
                "{} '{}'. {}: {}",
                i18n::t("msg.locale.unknown_lang", app.lang()),
                arg,
                i18n::t("msg.locale.lang_available", app.lang()),
                language_ids().join(", ")
            ));
            return;
        };
        app.config.tui.language = language.to_string();
        app.engine.set_language(language);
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
                i18n::t("msg.language_changed", app.lang()),
                label
            ),
        });
    }
}

fn open_language_picker(app: &mut App) {
    let current = app.config.tui.language.clone();
    let langs = language_choices();
    let selected = langs.iter().position(|(id, _)| *id == current).unwrap_or(0);
    app.overlays.picker = Some(Picker {
        title: i18n::t("picker.language", app.lang()).to_string(),
        scroll: 0,
        filter: String::new(),
        items: langs
            .iter()
            .map(|(id, name)| {
                let active = if *id == current { " \u{25CF}" } else { "" };
                PickerItem {
                    label: name.to_string(),
                    value: id.to_string(),
                    hint: active.to_string(),
                    is_separator: false,
                }
            })
            .collect(),
        selected,
        action: PickerAction::ChangeLanguage,
    });
}

fn language_choices() -> &'static [(&'static str, &'static str)] {
    LANGUAGES
}

fn language_choice(id: &str) -> Option<(&'static str, &'static str)> {
    language_choices()
        .iter()
        .copied()
        .find(|(language_id, _)| *language_id == id)
}

fn language_ids() -> Vec<&'static str> {
    language_choices().iter().map(|(id, _)| *id).collect()
}

pub(super) fn cmd_theme(app: &mut App) {
    app.dark_theme = !app.dark_theme;
    set_theme_dark(app.dark_theme);
    app.config.tui.theme = theme_config_value(app.dark_theme).to_string();
    let name = theme_display_name(app.dark_theme);
    if let Err(e) = app.config.save() {
        app.push_system_msg(format!(
            "\u{2713} {}: {} ({}: {})",
            i18n::t("msg.locale.theme_changed", app.lang()),
            name,
            i18n::t("msg.settings_save_failed", app.lang()),
            e
        ));
    } else {
        app.toast = Some(Toast::new(
            i18n::t("msg.settings_saved", app.lang()).to_string(),
            std::time::Duration::from_secs(2),
        ));
        app.push_system_msg(format!(
            "\u{2713} {}: {}",
            i18n::t("msg.locale.theme_changed", app.lang()),
            name
        ));
    }
    // Invalidate cache so next render uses the new theme colors.
    app.render_cache.lines.clear();
}

fn theme_config_value(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

fn theme_display_name(dark: bool) -> &'static str {
    if dark { "Dark" } else { "Light" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_values_match_runtime_state() {
        assert_eq!(theme_config_value(true), "dark");
        assert_eq!(theme_config_value(false), "light");
        assert_eq!(theme_display_name(true), "Dark");
        assert_eq!(theme_display_name(false), "Light");
    }

    #[test]
    fn language_choice_accepts_supported_languages() {
        assert_eq!(language_choice("en").map(|(id, _)| id), Some("en"));
        assert_eq!(language_choice("ko").map(|(id, _)| id), Some("ko"));
        assert_eq!(
            language_ids(),
            vec!["en", "ko", "ja", "zh", "es", "fr", "de"]
        );
    }

    #[test]
    fn language_choice_rejects_unknown_languages() {
        assert!(language_choice("").is_none());
        assert!(language_choice("english").is_none());
        assert!(language_choice("../ko").is_none());
    }
}
