//! rssterm on GPUI: the window and the model behind it (plan-gpui.md §4, G2).
//!
//! The binary (`rssterm-gpui`) only starts GPUI and calls [`run`].

pub mod assets;
pub mod format;
pub mod keys;
pub mod model;
pub mod runtime;
pub mod theme;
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

/// The Tauri app's identifier: its data folder is ours, so both read the same database.
pub const APP_ID: &str = "com.sanjee.rssterm";

/// Where the database lives: `RSSTERM_DATA_DIR`, else the platform's data folder under
/// [`APP_ID`] (`~/Library/Application Support/com.sanjee.rssterm` on macOS,
/// `~/.local/share/com.sanjee.rssterm` on Linux), as Tauri's `app_data_dir()` has it.
pub fn data_dir() -> anyhow::Result<PathBuf> {
    if let Some(dir) = std::env::var_os("RSSTERM_DATA_DIR") {
        return Ok(dir.into());
    }
    Ok(dirs::data_dir()
        .context("no data folder on this platform")?
        .join(APP_ID))
}

/// Opens the database as the Tauri shell does: starter feeds on first run, then the
/// retention prune.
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
    blackbird::theme::apply(theme::palette(), cx);
    keys::bind(cx);
    cx.on_action(|_: &keys::Quit, cx| cx.quit());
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
    let model = cx.new(|cx| AppModel::new(db, Some(syncer), Some(events), cx));
    let window = cx.open_window(window_options(cx), |window, cx| {
        cx.new(|cx| Workspace::new(model, window, cx))
    })?;
    Ok(window)
}

/// The whole app: call from `main` inside GPUI's `run`.
pub fn run(cx: &mut App) -> anyhow::Result<()> {
    init(cx);
    let db = open_db()?;
    open_window(db, cx)?;
    // One window: closing it quits, as on Linux and as the Tauri app does.
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
    Ok(())
}
