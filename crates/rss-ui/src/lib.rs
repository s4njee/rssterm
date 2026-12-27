//! rssterm on GPUI: the window and the model behind it (plan-gpui.md §4, G2).
//!
//! The binary (`rssterm`) only starts GPUI and calls [`run`].

pub mod assets;
pub mod demo;
pub mod format;
mod http;
pub mod keys;
pub mod model;
mod reader;
mod reader_comments;
pub mod runtime;
pub mod theme;
mod window_state;
pub mod workspace;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, size,
};
use rss_core::db::{self, Db};
use rss_core::settings;

use crate::model::AppModel;
use crate::runtime::Syncer;
use crate::workspace::Workspace;

/// Retains the Tauri app's identifier so existing databases open in place.
pub const APP_ID: &str = "com.sanjee.rssterm";

/// Where the database lives: `RSSTERM_DATA_DIR`, else the platform's data folder under
/// [`APP_ID`] (`~/Library/Application Support/com.sanjee.rssterm` on macOS,
/// `~/.local/share/com.sanjee.rssterm` on Linux).
pub fn data_dir() -> anyhow::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("RSSTERM_DATA_DIR") {
        return Ok(dir.into());
    }
    Ok(dirs::data_dir()
        .context("no data folder on this platform")?
        .join(APP_ID))
}

/// Opens the database, installs the starter feeds on first run, and applies retention.
pub fn open_db() -> anyhow::Result<Arc<Db>> {
    let db = Arc::new(Db::open(&data_dir()?.join("rssterm.db"))?);
    db.with(db::defaults::install)?;
    let pruned = db.with(|conn| match settings::load(conn)?.retention() {
        Some(days) => db::repo::prune_articles(conn, days),
        None => Ok(0),
    });
    if let Err(error) = pruned {
        eprintln!("could not prune old articles: {error}");
    }
    Ok(db)
}

/// Fonts, theme and keys: everything a window needs before it opens.
pub fn init(cx: &mut App) {
    blackbird::fonts::load(cx).expect("bundled fonts");
    cx.text_system()
        .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
            "../assets/fonts/Inter-Italic.ttf"
        ))])
        .expect("bundled Inter Italic");
    theme::Appearance::default().apply(cx.window_appearance(), cx);
    keys::bind(cx);
    cx.bind_keys(mkit::text_field::default_key_bindings());
    cx.bind_keys(mkit::select::default_key_bindings());
    cx.bind_keys(mkit::context_menu::default_key_bindings());
    cx.bind_keys(mkit::tabs::default_key_bindings());
    cx.bind_keys(mkit::switch::default_key_bindings());
    cx.on_action(|_: &keys::Quit, cx| cx.quit());
    #[cfg(target_os = "macos")]
    cx.set_menus([
        gpui::Menu::new("rssterm").items([
            gpui::MenuItem::action("Settings…", keys::ShowSettings),
            gpui::MenuItem::separator(),
            gpui::MenuItem::action("Quit rssterm", keys::Quit),
        ]),
        gpui::Menu::new("File").items([
            gpui::MenuItem::action("Add Feed…", keys::AddFeed),
            gpui::MenuItem::separator(),
            gpui::MenuItem::action("Import OPML…", keys::ImportOpml),
            gpui::MenuItem::action("Export OPML…", keys::ExportOpml),
        ]),
        gpui::Menu::new("View").items([
            gpui::MenuItem::action("Search", keys::Search),
            gpui::MenuItem::action("Refresh", keys::RefreshAll),
            gpui::MenuItem::action("Toggle Sidebar", keys::ToggleSidebar),
        ]),
        gpui::Menu::new("Help")
            .items([gpui::MenuItem::action("Keyboard Shortcuts", keys::ShowHelp)]),
    ]);
}

pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(gpui::px(1420.), gpui::px(900.)),
            cx,
        ))),
        window_min_size: Some(size(gpui::px(700.), gpui::px(600.))),
        titlebar: Some(TitlebarOptions {
            title: Some("rssterm".into()),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: cfg!(target_os = "macos").then(workspace::traffic_lights),
        }),
        window_decorations: Some(if cfg!(target_os = "macos") {
            WindowDecorations::Server
        } else {
            WindowDecorations::Client
        }),
        app_id: Some(APP_ID.into()),
        ..Default::default()
    }
}

/// Opens the main window over `db`, with sync running.
pub fn open_window(db: Arc<Db>, cx: &mut App) -> anyhow::Result<WindowHandle<Workspace>> {
    let (syncer, events) = Syncer::start(db.clone())?;
    cx.set_http_client(Arc::new(http::ImageClient::new(syncer.runtime().clone())?));
    if let Ok(appearance) = db.with(theme::Appearance::load) {
        appearance.apply(cx.window_appearance(), cx);
    }
    let mut options = window_options(cx);
    if let Ok(Some(saved)) = db.with(|conn| Ok(window_state::load(conn, cx))) {
        options.window_bounds = Some(saved);
    }
    let model = cx.new(|cx| AppModel::new(db, Some(syncer), Some(events), cx));
    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| Workspace::new(model, window, cx))
    })?;
    Ok(window)
}

/// The whole app: call from `main` inside GPUI's `run`.
pub fn run(demo_mode: bool, cx: &mut App) -> anyhow::Result<()> {
    init(cx);
    if demo_mode {
        let db = demo::database()?;
        let options = window_options(cx);
        let model = cx.new(|cx| AppModel::new(db, None, None, cx));
        cx.open_window(options, |window, cx| {
            cx.new(|cx| Workspace::new(model, window, cx))
        })?;
    } else {
        open_window(open_db()?, cx)?;
    }
    // Closing the app's only window quits.
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
    Ok(())
}
