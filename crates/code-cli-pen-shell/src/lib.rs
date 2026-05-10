//! Tauri webview shell for the pen-pwa dashboard.
//!
//! Hosts the Tauri 2.x runtime that renders the pen-pwa in a desktop
//! webview. The TUI invokes this through the `code-cli pen-shell --url`
//! subcommand (see `code-cli-tools::dashboard`); running here keeps the OS
//! main thread free for tao on macOS / WebView2 on Windows.
//!
//! # What this layer enforces
//! - **F5 / Ctrl+R / Ctrl+Shift+R blocked** via an `initialization_script`
//!   on the webview, so a misclick can't drop in-progress canvas state.
//! - **Native menubar bridged to PWA** — `AppMenu.vue` hides its web
//!   menubar when `IS_TAURI` is truthy (assuming an OS native menu will
//!   take over), so without a registered native menu the dashboard ships
//!   no menu at all. This shell installs a native menu whose item IDs
//!   match the keys handled by `pen-pwa/src/composables/use-menu.ts`'s
//!   `MENU_ACTIONS` map; click events are forwarded to the webview as
//!   `menu-event` payloads which the PWA's `useMenu()` listener already
//!   dispatches against the editor store.
//! - **DevTools in debug builds only** — Tauri 2.x default behavior.
//! - **No IPC commands** — capability set is `core:default`. All traffic
//!   between the webview and the rest of code-cli flows through pen-server
//!   over localhost HTTP/WS, per `docs/PEN_TAURI_PLAN.md` §13.
//!
//! # Status
//! Steps 1-2-4 of `docs/PEN_TAURI_PLAN.md` §7. Window URL is now wired to
//! the runtime `--url` argument (Step 2 dynamic URL); reload-blocking
//! and lifecycle integration land here in Step 4.

use anyhow::{Context, Result};
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, Wry};

/// JS injected before every page load. Blocks F5, Ctrl+R, and Ctrl+Shift+R
/// so a misclick or muscle-memory keystroke doesn't reload the SPA and
/// drop unsaved canvas state. Runs in the capture phase to win over
/// any pen-pwa key handlers.
const BLOCK_RELOAD_JS: &str = r#"
(function () {
    const block = function (e) {
        if (e.key === 'F5' || (e.ctrlKey && (e.key === 'r' || e.key === 'R'))) {
            e.preventDefault();
            e.stopPropagation();
            e.stopImmediatePropagation();
        }
    };
    document.addEventListener('keydown', block, true);
    window.addEventListener('keydown', block, true);
})();
"#;

/// Errors produced by the shell.
#[derive(Debug, thiserror::Error)]
pub enum ShellError {
    /// Tauri runtime failure (window creation, event loop, IPC).
    #[error("tauri runtime error: {0}")]
    Tauri(#[from] tauri::Error),
}

/// WebView event name the PWA's `useMenu()` listener subscribes to.
/// Keep in sync with `pen-pwa/src/composables/use-menu.ts:114`.
const MENU_EVENT: &str = "menu-event";

/// Build the native menu whose item IDs match
/// `pen-pwa/src/composables/use-menu.ts`'s `MENU_ACTIONS` keys.
/// IDs not in that map would land as no-ops in the webview, so we only
/// register entries with a downstream handler — `undo`/`redo`/clipboard
/// stay on the PWA's keyboard-shortcut path because the PWA never wired
/// them through `menu-event`.
fn build_app_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<Wry>> {
    let new_item = MenuItemBuilder::with_id("new", "New")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;
    let open_item = MenuItemBuilder::with_id("open", "Open...")
        .accelerator("CmdOrCtrl+O")
        .build(app)?;
    let save_item = MenuItemBuilder::with_id("save", "Save")
        .accelerator("CmdOrCtrl+S")
        .build(app)?;
    let export_item = MenuItemBuilder::with_id("export", "Export Selection")
        .accelerator("CmdOrCtrl+Shift+E")
        .build(app)?;
    let close_item = MenuItemBuilder::with_id("close", "Close").build(app)?;

    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&new_item)
        .item(&open_item)
        .separator()
        .item(&save_item)
        .separator()
        .item(&export_item)
        .item(&close_item)
        .build()?;

    let duplicate_item = MenuItemBuilder::with_id("duplicate", "Duplicate")
        .accelerator("CmdOrCtrl+D")
        .build(app)?;
    let delete_item = MenuItemBuilder::with_id("delete", "Delete")
        .accelerator("Delete")
        .build(app)?;
    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&duplicate_item)
        .item(&delete_item)
        .build()?;

    let zoom_100 = MenuItemBuilder::with_id("zoom-100", "Zoom to 100%")
        .accelerator("CmdOrCtrl+0")
        .build(app)?;
    let zoom_fit = MenuItemBuilder::with_id("zoom-fit", "Zoom to Fit")
        .accelerator("CmdOrCtrl+1")
        .build(app)?;
    let zoom_selection = MenuItemBuilder::with_id("zoom-selection", "Zoom to Selection")
        .accelerator("CmdOrCtrl+2")
        .build(app)?;
    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&zoom_100)
        .item(&zoom_fit)
        .item(&zoom_selection)
        .build()?;

    let group_item = MenuItemBuilder::with_id("group", "Group")
        .accelerator("CmdOrCtrl+G")
        .build(app)?;
    let ungroup_item = MenuItemBuilder::with_id("ungroup", "Ungroup")
        .accelerator("CmdOrCtrl+Shift+G")
        .build(app)?;
    let create_component = MenuItemBuilder::with_id("create-component", "Create Component")
        .accelerator("CmdOrCtrl+Alt+K")
        .build(app)?;
    let create_component_set =
        MenuItemBuilder::with_id("create-component-set", "Create Component Set").build(app)?;
    let detach_instance =
        MenuItemBuilder::with_id("detach-instance", "Detach Instance").build(app)?;
    let object_menu = SubmenuBuilder::new(app, "Object")
        .item(&group_item)
        .item(&ungroup_item)
        .separator()
        .item(&create_component)
        .item(&create_component_set)
        .item(&detach_instance)
        .build()?;

    MenuBuilder::new(app)
        .item(&file_menu)
        .item(&edit_menu)
        .item(&view_menu)
        .item(&object_menu)
        .build()
}

/// Run the Tauri shell event loop pointing the webview at `url`.
///
/// Blocks the calling thread until the user closes the window. The URL
/// is bound at startup via `WebviewWindowBuilder` (Tauri 2.x), which lets
/// callers (typically the TUI's `prep_pipeline`) point the shell at
/// whichever ephemeral port pen-server actually settled on rather than
/// the static 9515 baked into `tauri.conf.json`.
pub fn run(url: &str) -> Result<()> {
    let url_string = url.to_string();
    tauri::Builder::default()
        // The upstream PWA's `useMenu()` actions for File → Open / Save /
        // Export go through `@tauri-apps/plugin-dialog` (file picker) and
        // `@tauri-apps/plugin-fs` (read/write the user-picked path); without
        // both plugins registered the webview gets `Command plugin:dialog|open
        // not allowed by ACL`. Permissions are listed in
        // `capabilities/default.json` (`dialog:default`, `fs:default`,
        // plus `fs:scope` with `**` so user-chosen paths outside any
        // predefined scope still resolve).
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .on_menu_event(|app, event| {
            let id = event.id().0.clone();
            if let Some(window) = app.get_webview_window("main")
                && let Err(err) = window.emit(MENU_EVENT, id.as_str())
            {
                tracing::warn!(
                    target = "code-cli::pen_shell",
                    "menu-event emit failed for id '{id}': {err}"
                );
            }
        })
        .setup(move |app| {
            let menu =
                build_app_menu(app.handle()).map_err(|err| -> Box<dyn std::error::Error> {
                    format!("build native menu: {err}").into()
                })?;
            app.set_menu(menu)
                .map_err(|err| -> Box<dyn std::error::Error> {
                    format!("install native menu: {err}").into()
                })?;

            let target =
                url_string
                    .parse::<tauri::Url>()
                    .map_err(|err| -> Box<dyn std::error::Error> {
                        format!("invalid pen-shell url '{url_string}': {err}").into()
                    })?;
            let _window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(target))
                .title("pen-pwa — code-cli")
                .inner_size(1400.0, 900.0)
                .min_inner_size(800.0, 600.0)
                .resizable(true)
                .initialization_script(BLOCK_RELOAD_JS)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .context("tauri runtime crashed")?;
    Ok(())
}
