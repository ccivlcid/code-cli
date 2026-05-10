use crate::mcp_config::{custom_server_config, validate_server_name};
use crate::{App, PendingAction};
use code_cli_core::config::McpServerConfig;

pub(crate) struct McpUi {
    pub(crate) view: McpUiView,
    pub(crate) selected: usize,
    pub(crate) input: String,
    pub(crate) cursor: usize,
    pub(crate) error: Option<String>,
}

pub(crate) enum McpUiView {
    Dashboard,
    CustomName,
    CustomCommand { name: String },
    CustomPreview(McpCustomDraft),
    ConfirmRemove { name: String },
}

pub(crate) struct McpCustomDraft {
    pub(crate) name: String,
    pub(crate) command_line: String,
    pub(crate) config: McpServerConfig,
}

impl McpUi {
    fn dashboard() -> Self {
        Self {
            view: McpUiView::Dashboard,
            selected: 0,
            input: String::new(),
            cursor: 0,
            error: None,
        }
    }

    fn custom_name() -> Self {
        Self {
            view: McpUiView::CustomName,
            selected: 0,
            input: String::new(),
            cursor: 0,
            error: None,
        }
    }

    pub(crate) fn insert_str(&mut self, text: &str) {
        if !self.accepts_text() || text.is_empty() {
            return;
        }
        let byte_pos = self.byte_cursor();
        self.input.insert_str(byte_pos, text);
        self.cursor += text.chars().count();
    }

    pub(crate) fn insert_char(&mut self, ch: char) {
        let mut buf = [0; 4];
        self.insert_str(ch.encode_utf8(&mut buf));
    }

    pub(crate) fn backspace(&mut self) {
        if self.cursor == 0 || !self.accepts_text() {
            return;
        }
        self.cursor -= 1;
        let byte_pos = self.byte_cursor();
        self.input.remove(byte_pos);
    }

    pub(crate) fn accepts_text(&self) -> bool {
        matches!(
            self.view,
            McpUiView::CustomName | McpUiView::CustomCommand { .. }
        )
    }

    fn byte_cursor(&self) -> usize {
        self.input
            .char_indices()
            .nth(self.cursor)
            .map(|(idx, _)| idx)
            .unwrap_or(self.input.len())
    }
}

pub(crate) fn open_mcp_dashboard(app: &mut App) {
    app.overlays.mcp_ui = Some(McpUi::dashboard());
}

pub(crate) fn open_mcp_custom(app: &mut App) {
    app.overlays.mcp_ui = Some(McpUi::custom_name());
}

pub(crate) fn sorted_server_names(app: &App) -> Vec<String> {
    let mut names = app.config.mcp.keys().cloned().collect::<Vec<_>>();
    names.sort();
    names
}

pub(crate) fn selected_server_name(app: &App) -> Option<String> {
    sorted_server_names(app).get(selected_index(app)).cloned()
}

pub(crate) fn submit_name(app: &mut App) {
    let Some(name) = app
        .overlays
        .mcp_ui
        .as_ref()
        .map(|ui| ui.input.trim().to_string())
    else {
        return;
    };
    if let Err(e) = validate_new_name(app, &name) {
        set_mcp_error(app, e);
        return;
    }
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.view = McpUiView::CustomCommand { name };
        ui.input.clear();
        ui.cursor = 0;
        ui.error = None;
    }
}

pub(crate) fn submit_command(app: &mut App) {
    let Some((name, command_line)) = custom_command_input(app) else {
        return;
    };
    match custom_server_config(&command_line, &app.cwd) {
        Ok(config) => set_preview(app, name, command_line, config),
        Err(e) => set_mcp_error(app, e),
    }
}

pub(crate) fn accept_preview(app: &mut App) {
    let Some(McpUiView::CustomPreview(draft)) = app.overlays.mcp_ui.as_ref().map(|ui| &ui.view)
    else {
        return;
    };
    app.pending_action = Some(PendingAction::McpAdd {
        name: draft.name.clone(),
        config: draft.config.clone(),
    });
    app.overlays.mcp_ui = None;
}

pub(crate) fn edit_preview(app: &mut App) {
    let Some(McpUiView::CustomPreview(draft)) = app.overlays.mcp_ui.as_ref().map(|ui| &ui.view)
    else {
        return;
    };
    app.overlays.mcp_ui = Some(McpUi {
        view: McpUiView::CustomCommand {
            name: draft.name.clone(),
        },
        selected: 0,
        input: draft.command_line.clone(),
        cursor: draft.command_line.chars().count(),
        error: None,
    });
}

pub(crate) fn confirm_remove(app: &mut App) {
    let Some(name) = selected_server_name(app) else {
        set_mcp_error(app, "No MCP server selected.".to_string());
        return;
    };
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.view = McpUiView::ConfirmRemove { name };
        ui.error = None;
    }
}

pub(crate) fn accept_remove(app: &mut App) {
    let Some(McpUiView::ConfirmRemove { name }) = app.overlays.mcp_ui.as_ref().map(|ui| &ui.view)
    else {
        return;
    };
    app.pending_action = Some(PendingAction::McpRemove(name.clone()));
    app.overlays.mcp_ui = None;
}

pub(crate) fn reload_selected(app: &mut App) {
    match selected_server_name(app) {
        Some(name) => app.pending_action = Some(PendingAction::McpReload(Some(name))),
        None => set_mcp_error(app, "No MCP server selected.".to_string()),
    }
}

pub(crate) fn selected_index(app: &App) -> usize {
    let max = app.config.mcp.len().saturating_sub(1);
    app.overlays
        .mcp_ui
        .as_ref()
        .map(|ui| ui.selected.min(max))
        .unwrap_or(0)
}

fn validate_new_name(app: &App, name: &str) -> Result<(), String> {
    validate_server_name(name)?;
    if app.config.mcp.contains_key(name) {
        Err(format!("MCP server already exists: {name}"))
    } else {
        Ok(())
    }
}

fn custom_command_input(app: &App) -> Option<(String, String)> {
    let ui = app.overlays.mcp_ui.as_ref()?;
    let McpUiView::CustomCommand { name } = &ui.view else {
        return None;
    };
    Some((name.clone(), ui.input.trim().to_string()))
}

fn set_preview(app: &mut App, name: String, command_line: String, config: McpServerConfig) {
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.view = McpUiView::CustomPreview(McpCustomDraft {
            name,
            command_line,
            config,
        });
        ui.error = None;
    }
}

fn set_mcp_error(app: &mut App, error: String) {
    if let Some(ui) = &mut app.overlays.mcp_ui {
        ui.error = Some(error);
    }
}
