//! Reverse history search and bounded retention for the input history
//! ring buffer.

use crate::App;

impl App {
    /// Search input_history in reverse for entries containing `query`.
    /// Returns the nth match (0 = most recent).
    pub(crate) fn search_history(&self, query: &str, skip: usize) -> Option<String> {
        if query.is_empty() {
            return None;
        }
        let lower = query.to_lowercase();
        self.input_history
            .iter()
            .rev()
            .filter(|h| h.to_lowercase().contains(&lower))
            .nth(skip)
            .cloned()
    }

    /// Trim input history to prevent unbounded growth.
    pub(crate) fn trim_history(&mut self) {
        const MAX_HISTORY: usize = 500;
        if self.input_history.len() > MAX_HISTORY {
            self.input_history
                .drain(..self.input_history.len() - MAX_HISTORY);
        }
    }
}
