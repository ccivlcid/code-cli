//! Picker overlay results: applied when the user confirms a selection.

use crate::{
    App, PendingAction, Picker, PickerAction, Toast, apply_mention_selection, apply_pet_selection,
    apply_provider_change, command_requires_input, handle_slash_command, i18n,
    refresh_welcome_message,
};
use code_cli_core::query::TurnEvent;

pub(super) fn apply_picker_selection(
    app: &mut App,
    picked: Picker,
    event_rx: &mut Option<tokio::sync::mpsc::UnboundedReceiver<TurnEvent>>,
) {
    let Some(item) = picked.items.get(picked.selected) else {
        return;
    };
    let value = item.value.clone();
    let label = item.label.clone();
    match picked.action {
        PickerAction::RunCommand => {
            apply_command_selection(app, &value);
        }
        PickerAction::InsertMention => {
            apply_mention_selection(app, &value);
        }
        PickerAction::ChangeModel => {
            app.config.default_provider_entry_mut().model = value.clone();
            app.engine.set_model(value);
            crate::sync_runtime_status_state(app);
            if let Some(cron) = &app.cron {
                cron.update_provider_model(app.engine.provider.clone(), app.engine.model.clone());
            }
            persist_config(app);
            refresh_welcome_message(app);
            app.push_system_msg(format!(
                "\u{2713} {}: {}",
                i18n::t("msg.model_changed", app.lang()),
                label
            ));
        }
        PickerAction::ChangeProvider => {
            apply_provider_change(app, value, label);
        }
        PickerAction::PlanPipelineMenu
        | PickerAction::PlanPipelineDesignProvider
        | PickerAction::PlanPipelineDesignModel
        | PickerAction::PlanPipelineDevelopmentProvider
        | PickerAction::PlanPipelineDevelopmentModel => {
            crate::apply_plan_pipeline_selection(app, picked.action, value);
        }
        PickerAction::ChangeApproval => {
            let mode = code_cli_tools::PermissionMode::from(value.as_str());
            crate::apply_approval_policy(app, mode);
        }
        PickerAction::ChangeLanguage => {
            app.config.tui.language = value.clone();
            app.engine.set_language(&value);
            persist_config(app);
            refresh_welcome_message(app);
            app.push_system_msg(format!(
                "\u{2713} {}: {}",
                i18n::t("msg.language_changed", &value),
                label
            ));
        }
        PickerAction::ChangePet => {
            apply_pet_selection(app, &value);
        }
        PickerAction::ResumeSession => {
            app.pending_action = Some(PendingAction::LoadSession(value));
        }
        PickerAction::PenEditVariant => {
            crate::commands::apply_pen_edit_variant_selection(app, &value);
        }
        PickerAction::PenEditConflict => {
            crate::commands::apply_pen_edit_conflict_selection(app, &value);
        }
    }
    let _ = event_rx;
}

pub(super) fn keep_picker_selection_visible(picker: &mut Picker, visible_count: usize) {
    if visible_count == 0 {
        picker.scroll = 0;
        return;
    }
    if picker.selected < picker.scroll {
        picker.scroll = picker.selected;
    } else if picker.selected >= picker.scroll + visible_count {
        picker.scroll = picker.selected + 1 - visible_count;
    }
    picker.scroll = picker
        .scroll
        .min(picker.items.len().saturating_sub(visible_count));
}

fn apply_command_selection(app: &mut App, command: &str) {
    if command_requires_input(command) {
        app.input_set(format!("{} ", command));
        return;
    }
    let should_exit = handle_slash_command(app, command);
    if should_exit {
        app.push_system_msg("Use /exit from the input line to quit.".to_string());
    }
}

fn persist_config(app: &mut App) {
    match app.config.save() {
        Ok(()) => {
            app.toast = Some(Toast::new(
                "settings saved".to_string(),
                std::time::Duration::from_secs(2),
            ));
        }
        Err(e) => {
            app.push_system_msg(format!("Failed to save settings: {}", e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PickerItem;

    fn picker(selected: usize, scroll: usize, len: usize) -> Picker {
        Picker {
            title: "Test".to_string(),
            items: (0..len)
                .map(|i| PickerItem {
                    label: format!("item {}", i),
                    value: i.to_string(),
                    hint: String::new(),
                    is_separator: false,
                })
                .collect(),
            selected,
            scroll,
            filter: String::new(),
            action: PickerAction::RunCommand,
        }
    }

    #[test]
    fn keeps_selection_visible_when_moving_down() {
        let mut picker = picker(15, 0, 30);

        keep_picker_selection_visible(&mut picker, 12);

        assert_eq!(picker.scroll, 4);
    }

    #[test]
    fn keeps_selection_visible_when_moving_up() {
        let mut picker = picker(3, 10, 30);

        keep_picker_selection_visible(&mut picker, 12);

        assert_eq!(picker.scroll, 3);
    }

    #[test]
    fn clamps_scroll_to_available_items() {
        let mut picker = picker(2, 50, 5);

        keep_picker_selection_visible(&mut picker, 12);

        assert_eq!(picker.scroll, 0);
    }

    #[test]
    fn subagent_command_prefills_input_from_palette() {
        assert!(command_requires_input("/subagent"));
    }

    #[test]
    fn picker_commands_without_required_args_execute_directly() {
        assert!(!command_requires_input("/help"));
        assert!(!command_requires_input("/provider"));
        assert!(!command_requires_input("/save"));
        assert!(!command_requires_input("/cron"));
    }

    #[test]
    fn init_command_prefills_input_from_palette() {
        assert!(command_requires_input("/init"));
    }
}
