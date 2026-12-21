//! The native application menu.
//!
//! Its reason for existing is OPML import/export: the design has no settings
//! surface, and the platform menu is where users look for import/export anyway.
//! The rest of the menu is rebuilt from predefined items because setting a
//! custom menu replaces Tauri's default wholesale — without Edit, the add-feed
//! field would lose Cmd-V, which is how a feed URL actually gets entered.

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_dialog::DialogExt;

use rss_core::db::repo;
use rss_core::error::Result;
use rss_core::opml;

use crate::AppState;

/* Menu item ids. These are matched by [`handle_event`], so a change here has to
 * be mirrored there — the compiler cannot catch a typo in a string id. */

pub const IMPORT_OPML: &str = "import_opml";
pub const EXPORT_OPML: &str = "export_opml";
pub const SETTINGS: &str = "settings";

/// Asks the frontend to open the settings prompt. The menu item exists because
/// ⌘, is where every macOS user looks first; `,` in the app does the same thing.
pub const OPEN_SETTINGS: &str = "settings:open";

/// Emitted after an import so the UI can pick up the new feeds.
pub const OPML_IMPORTED: &str = "opml:imported";
/// Emitted when import/export fails, so the failure is visible in the app
/// rather than only in a log the user will never read.
pub const OPML_ERROR: &str = "opml:error";

/// Builds the whole application menu.
///
/// Every submenu is rebuilt here, including the ones the platform would
/// otherwise supply: `set_menu` replaces Tauri's default wholesale, so anything
/// omitted simply disappears. Edit in particular has to be present or the
/// add-feed field loses Cmd-V.
///
/// Returns the assembled menu for `app.set_menu`; the caller is responsible for
/// registering [`handle_event`] to act on it.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let about = PredefinedMenuItem::about(
        app,
        Some("About rssterm"),
        Some(AboutMetadata {
            name: Some("rssterm".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            comments: Some("A keyboard-first RSS reader with a terminal aesthetic.".into()),
            ..Default::default()
        }),
    )?;

    let app_menu = Submenu::with_items(
        app,
        "rssterm",
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, SETTINGS, "Settings…", true, Some("CmdOrCtrl+,"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(app, IMPORT_OPML, "Import OPML…", true, None::<&str>)?,
            &MenuItem::with_id(app, EXPORT_OPML, "Export OPML…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;

    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;

    Menu::with_items(app, &[&app_menu, &file_menu, &edit_menu, &window_menu])
}

/// Dispatches a menu click.
///
/// `id` is the clicked item's id, matched against the constants above;
/// anything unrecognised (the predefined items, which the platform handles) is
/// ignored. Returns immediately — the OPML actions open a file dialog and do
/// their work in its callback, so nothing here blocks the menu.
pub fn handle_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        IMPORT_OPML => import(app.clone()),
        EXPORT_OPML => export(app.clone()),
        // The prompt itself lives in the webview, so this only rings the bell.
        SETTINGS => {
            let _ = app.emit(OPEN_SETTINGS, ());
        }
        _ => {}
    }
}

fn import<R: Runtime>(app: AppHandle<R>) {
    app.dialog()
        .file()
        .add_filter("OPML", &["opml", "xml"])
        .pick_file(move |picked| {
            let Some(picked) = picked else { return };
            let Ok(path) = picked.into_path() else { return };

            match import_file(&app, &path) {
                Ok(report) => {
                    let _ = app.emit(OPML_IMPORTED, report);
                }
                Err(error) => {
                    let _ = app.emit(OPML_ERROR, error.to_string());
                }
            }
        });
}

fn import_file<R: Runtime>(
    app: &AppHandle<R>,
    path: &std::path::Path,
) -> Result<rss_core::models::ImportReport> {
    let xml = std::fs::read_to_string(path)
        .map_err(|e| rss_core::error::AppError::Other(format!("could not read the file: {e}")))?;
    let entries = opml::parse_opml(&xml)?;
    let state = app.state::<AppState>();
    state.db.with(|conn| opml::import_feeds(conn, &entries))
}

fn export<R: Runtime>(app: AppHandle<R>) {
    let xml = {
        let state = app.state::<AppState>();
        state.db.with(|conn| {
            let folders = repo::list_folders(conn)?;
            let feeds = repo::list_feeds(conn)?;
            Ok(opml::build_opml(&folders, &feeds))
        })
    };

    let xml = match xml {
        Ok(xml) => xml,
        Err(error) => {
            let _ = app.emit(OPML_ERROR, error.to_string());
            return;
        }
    };

    app.dialog()
        .file()
        .add_filter("OPML", &["opml"])
        .set_file_name("rssterm-subscriptions.opml")
        .save_file(move |picked| {
            let Some(picked) = picked else { return };
            let Ok(path) = picked.into_path() else { return };
            if let Err(e) = std::fs::write(&path, xml) {
                let _ = app.emit(OPML_ERROR, format!("could not write the file: {e}"));
            }
        });
}
