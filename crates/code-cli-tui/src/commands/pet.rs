//! Slash command — `/pet` selects (or disables) the prompt mascot.
//!
//! No-arg form opens a picker overlay; `/pet off` disables the pet; `/pet on`
//! re-enables the last selected pet (or the default if none was set);
//! `/pet <name>` selects a specific pet directly.

use crate::render::pet::PetKind;
use crate::*;

pub(super) fn cmd_pet(app: &mut App, arg: &str) {
    if arg.is_empty() {
        open_pet_picker(app);
        return;
    }
    let lowered = arg.trim().to_lowercase();
    match lowered.as_str() {
        "off" | "none" | "disable" | "hide" => {
            apply_pet_choice(app, None);
        }
        "on" | "enable" | "show" => {
            let kind = app.current_pet.unwrap_or_default();
            apply_pet_choice(app, Some(kind));
        }
        _ => match PetKind::from_name(&lowered) {
            Some(kind) => apply_pet_choice(app, Some(kind)),
            None => {
                app.push_system_msg(format!(
                    "Unknown pet '{}'. Available: {} | off, on",
                    arg,
                    available_names()
                ));
            }
        },
    }
}

fn open_pet_picker(app: &mut App) {
    let current = app.current_pet;
    let mut items: Vec<PickerItem> = Vec::with_capacity(PetKind::ALL.len() + 1);
    let off_active = if current.is_none() { " \u{25CF}" } else { "" };
    items.push(PickerItem {
        label: "Off (no pet)".to_string(),
        value: "off".to_string(),
        hint: off_active.to_string(),
        is_separator: false,
    });
    for &kind in PetKind::ALL {
        let active = if current == Some(kind) {
            " \u{25CF}"
        } else {
            ""
        };
        items.push(PickerItem {
            label: capitalize(kind.name()),
            value: kind.name().to_string(),
            hint: active.to_string(),
            is_separator: false,
        });
    }
    let selected = match current {
        None => 0,
        Some(kind) => 1 + PetKind::ALL.iter().position(|&k| k == kind).unwrap_or(0),
    };
    app.overlays.picker = Some(Picker {
        title: "Pet".to_string(),
        scroll: 0,
        filter: String::new(),
        selected,
        items,
        action: PickerAction::ChangePet,
    });
}

/// Apply a picker selection. Called by the picker dispatcher.
pub(crate) fn apply_pet_selection(app: &mut App, value: &str) {
    if value.eq_ignore_ascii_case("off") {
        apply_pet_choice(app, None);
    } else if let Some(kind) = PetKind::from_name(value) {
        apply_pet_choice(app, Some(kind));
    } else {
        app.push_system_msg(format!("Unknown pet selection: {}", value));
    }
}

fn apply_pet_choice(app: &mut App, choice: Option<PetKind>) {
    app.current_pet = choice;
    app.config.tui.pet = Some(match choice {
        None => "off".to_string(),
        Some(kind) => kind.name().to_string(),
    });
    let label = match choice {
        None => "off".to_string(),
        Some(kind) => kind.name().to_string(),
    };
    if let Err(e) = app.config.save() {
        app.push_system_msg(format!("Pet set to {} (config save failed: {})", label, e));
        return;
    }
    app.push_system_msg(format!("\u{2713} Pet: {}", label));
}

fn available_names() -> String {
    PetKind::ALL
        .iter()
        .map(|k| k.name())
        .collect::<Vec<_>>()
        .join(", ")
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
