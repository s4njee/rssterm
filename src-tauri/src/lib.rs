//! The Tauri shell over `rss-core`: commands, the menu, and the bridge that
//! turns the core's sync events into webview events.

pub mod commands;
pub mod menu;

use std::sync::Arc;

use rss_core::db::{self, Db};
use rss_core::models::SyncEvent;
use rss_core::settings;
use rss_core::sync::{self, SyncEvents, SyncGuard};
use tauri::{AppHandle, Emitter};

/// Shared state for the Tauri commands.
pub struct AppState {
    pub db: Arc<Db>,
    pub sync_guard: Arc<SyncGuard>,
    /// Where sync progress goes; [`forward_sync_events`] passes it to the webview.
    pub sync_events: SyncEvents,
}

/// Event names. Keep in sync with `SYNC_EVENTS` in `src/lib/types.ts`.
pub mod events {
    pub const SYNC_STARTED: &str = "sync:started";
    pub const SYNC_FEED_UPDATED: &str = "sync:feed-updated";
    pub const SYNC_FINISHED: &str = "sync:finished";
    pub const SYNC_ERROR: &str = "sync:error";
}

/// Emits each [`SyncEvent`] as the `sync:*` event the frontend listens for,
/// with the same payload as before the core moved out. Runs until the sender
/// side closes, which is when the app exits.
async fn forward_sync_events(app: AppHandle, receiver: async_channel::Receiver<SyncEvent>) {
    while let Ok(event) = receiver.recv().await {
        let _ = match event {
            SyncEvent::Started => app.emit(events::SYNC_STARTED, ()),
            SyncEvent::FeedUpdated(payload) => app.emit(events::SYNC_FEED_UPDATED, payload),
            SyncEvent::Finished(payload) => app.emit(events::SYNC_FINISHED, payload),
            SyncEvent::Error(payload) => app.emit(events::SYNC_ERROR, payload),
        };
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // Restores window size and position across restarts (tasks.md E11.2).
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            use tauri::Manager;

            let dir = app.path().app_data_dir()?;
            let db = Arc::new(Db::open(&dir.join("rssterm.db"))?);

            // Install the real starter subscriptions once. The marker lets a
            // user remove any of them later without having it reappear.
            db.with(db::defaults::install)?;

            // Prune once per launch rather than on a timer: it is housekeeping,
            // not a feature, and a long-running window has nothing new to prune.
            // Changing the setting prunes immediately, so this only catches
            // articles that aged past the window while the app was closed.
            let prune = db.with(|conn| {
                match settings::load(conn)?.retention() {
                    Some(days) => db::repo::prune_articles(conn, days),
                    None => Ok(0), // keep forever
                }
            });
            match prune {
                Ok(0) => {}
                Ok(pruned) => println!("pruned {pruned} read articles past the retention window"),
                // Housekeeping must never stop the app from opening.
                Err(error) => eprintln!("could not prune old articles: {error}"),
            }

            let sync_guard = Arc::new(SyncGuard::default());
            let (sync_events, receiver) = async_channel::unbounded();
            tauri::async_runtime::spawn(forward_sync_events(app.handle().clone(), receiver));
            app.manage(AppState {
                db: db.clone(),
                sync_guard: sync_guard.clone(),
                sync_events: sync_events.clone(),
            });

            app.set_menu(menu::build(app.handle())?)?;
            app.on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()));

            tauri::async_runtime::spawn(sync::run_scheduler(sync_events, db, sync_guard));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_folders,
            commands::list_feeds,
            commands::unread_summary,
            commands::list_articles,
            commands::count_articles,
            commands::get_article,
            commands::fetch_hn_comments,
            commands::set_read,
            commands::mark_filter_read,
            commands::toggle_star,
            commands::toggle_saved,
            commands::create_folder,
            commands::set_folder_collapsed,
            commands::rename_folder,
            commands::delete_folder,
            commands::add_feed,
            commands::remove_feed,
            commands::rename_feed,
            commands::move_feed,
            commands::refresh_all,
            commands::refresh_feed,
            commands::import_opml,
            commands::export_opml,
            commands::get_settings,
            commands::set_settings,
            commands::get_ui_state,
            commands::set_ui_state,
            commands::open_in_browser,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
