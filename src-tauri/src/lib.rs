pub mod commands;
pub mod db;
pub mod error;
pub mod menu;
pub mod models;
pub mod opml;
pub mod sync;

use std::sync::Arc;

use db::Db;
use sync::SyncGuard;

/// How long a read article is kept before it is pruned at startup.
///
/// Fixed rather than configurable: a reader that quietly grows forever is a
/// bug, and 90 days is far past when anyone re-reads a story they have already
/// seen. Starred and saved articles are never pruned, which is what those flags
/// are for. Exposed as a setting only if someone actually wants a different
/// number (backlog F7).
const RETENTION_DAYS: i64 = 90;

/// Shared state for the Tauri commands.
pub struct AppState {
    pub db: Arc<Db>,
    pub sync_guard: Arc<SyncGuard>,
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

            // The design seed is a development affordance only: it must never
            // be reachable from a release build, where an empty database is the
            // correct first-run state.
            #[cfg(debug_assertions)]
            if std::env::var("RSSTERM_SEED").is_ok() {
                db.with(db::seed::seed)?;
            }

            // Prune once per launch rather than on a timer: it is housekeeping,
            // not a feature, and a long-running window has nothing new to prune.
            match db.with(|conn| db::repo::prune_articles(conn, RETENTION_DAYS)) {
                Ok(0) => {}
                Ok(pruned) => {
                    println!("pruned {pruned} read articles older than {RETENTION_DAYS} days")
                }
                // Housekeeping must never stop the app from opening.
                Err(error) => eprintln!("could not prune old articles: {error}"),
            }

            let sync_guard = Arc::new(SyncGuard::default());
            app.manage(AppState {
                db: db.clone(),
                sync_guard: sync_guard.clone(),
            });

            app.set_menu(menu::build(app.handle())?)?;
            app.on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()));

            sync::spawn_scheduler(app.handle().clone(), db, sync_guard);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_folders,
            commands::list_feeds,
            commands::unread_summary,
            commands::list_articles,
            commands::count_articles,
            commands::get_article,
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
            commands::get_ui_state,
            commands::set_ui_state,
            commands::open_in_browser,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
