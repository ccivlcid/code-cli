//! Slash command recents/favorites tracking. Used by the command palette to
//! surface recently-run and starred commands at the top of the picker.

use crate::App;

impl App {
    pub(crate) fn record_command_use(&mut self, command: &str) {
        if !command.starts_with('/') {
            return;
        }
        self.command_recents.retain(|item| item != command);
        self.command_recents.insert(0, command.to_string());
        self.command_recents.truncate(8);
    }

    pub(crate) fn toggle_command_favorite(&mut self, command: &str) -> bool {
        if let Some(pos) = self
            .command_favorites
            .iter()
            .position(|item| item == command)
        {
            self.command_favorites.remove(pos);
            false
        } else {
            self.command_favorites.insert(0, command.to_string());
            self.command_favorites.truncate(12);
            true
        }
    }
}
