//! The IPC surface. These are thin: validate, delegate to `db::repo` or
//! `sync`, and return domain types. Keep logic out of here so it stays testable.

use tauri::State;

use crate::db::repo;
use crate::error::{AppError, Result};
use crate::models::{ArticleFull, ArticleListItem, Feed, Filter, Folder, ImportReport, UnreadSummary};
use crate::{opml, sync, AppState};

/// Pagination guard: a runaway `limit` would serialize the whole database
/// across the IPC boundary in one message.
const MAX_LIMIT: i64 = 500;

#[tauri::command]
pub async fn list_folders(state: State<'_, AppState>) -> Result<Vec<Folder>> {
    state.db.with(repo::list_folders)
}

#[tauri::command]
pub async fn list_feeds(state: State<'_, AppState>) -> Result<Vec<Feed>> {
    state.db.with(repo::list_feeds)
}

#[tauri::command]
pub async fn unread_summary(state: State<'_, AppState>) -> Result<UnreadSummary> {
    state.db.with(repo::unread_summary)
}

#[tauri::command]
pub async fn list_articles(
    state: State<'_, AppState>,
    filter: Filter,
    search: Option<String>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ArticleListItem>> {
    let limit = limit.clamp(1, MAX_LIMIT);
    let offset = offset.max(0);
    state
        .db
        .with(|conn| repo::list_articles(conn, filter, search.as_deref(), limit, offset))
}

#[tauri::command]
pub async fn get_article(state: State<'_, AppState>, id: i64) -> Result<ArticleFull> {
    state.db.with(|conn| repo::get_article(conn, id))
}

#[tauri::command]
pub async fn set_read(state: State<'_, AppState>, ids: Vec<i64>, read: bool) -> Result<()> {
    state.db.with(|conn| repo::set_read(conn, &ids, read))
}

#[tauri::command]
pub async fn mark_filter_read(state: State<'_, AppState>, filter: Filter) -> Result<usize> {
    state.db.with(|conn| repo::mark_filter_read(conn, filter))
}

#[tauri::command]
pub async fn toggle_star(state: State<'_, AppState>, id: i64) -> Result<bool> {
    state.db.with(|conn| repo::toggle_star(conn, id))
}

#[tauri::command]
pub async fn toggle_saved(state: State<'_, AppState>, id: i64) -> Result<bool> {
    state.db.with(|conn| repo::toggle_saved(conn, id))
}

#[tauri::command]
pub async fn create_folder(state: State<'_, AppState>, name: String) -> Result<i64> {
    state.db.with(|conn| repo::create_folder(conn, &name))
}

#[tauri::command]
pub async fn set_folder_collapsed(
    state: State<'_, AppState>,
    id: i64,
    collapsed: bool,
) -> Result<()> {
    state
        .db
        .with(|conn| repo::set_folder_collapsed(conn, id, collapsed))
}

#[tauri::command]
pub async fn rename_folder(state: State<'_, AppState>, id: i64, name: String) -> Result<()> {
    state.db.with(|conn| repo::rename_folder(conn, id, &name))
}

#[tauri::command]
pub async fn delete_folder(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.db.with(|conn| repo::delete_folder(conn, id))
}

#[tauri::command]
pub async fn remove_feed(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.db.with(|conn| repo::remove_feed(conn, id))
}

#[tauri::command]
pub async fn rename_feed(state: State<'_, AppState>, id: i64, title: String) -> Result<()> {
    state.db.with(|conn| repo::rename_feed(conn, id, &title))
}

#[tauri::command]
pub async fn move_feed(
    state: State<'_, AppState>,
    id: i64,
    folder_id: Option<i64>,
) -> Result<()> {
    state.db.with(|conn| repo::move_feed(conn, id, folder_id))
}

/* ---- sync ---- */

/// Subscribes to a feed URL, or to the feed advertised by a site URL.
#[tauri::command]
pub async fn add_feed(
    state: State<'_, AppState>,
    url: String,
    folder_id: Option<i64>,
) -> Result<Feed> {
    sync::add_feed(&state.db, &url, folder_id).await
}

/// Kicks off a full refresh. Returns as soon as the sync starts — progress
/// arrives on the `sync:*` events, so the UI is never blocked on the network.
#[tauri::command]
pub async fn refresh_all(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<()> {
    let db = state.db.clone();
    let guard = state.sync_guard.clone();
    tauri::async_runtime::spawn(async move {
        sync::refresh_all(app, db, guard).await;
    });
    Ok(())
}

#[tauri::command]
pub async fn refresh_feed(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<()> {
    let db = state.db.clone();
    tauri::async_runtime::spawn(async move {
        sync::refresh_feed(app, db, id).await;
    });
    Ok(())
}

/* ---- opml ---- */

/// Imports subscriptions from an OPML file.
///
/// Feeds are inserted without fetching them: an import of 200 feeds should not
/// block on 200 network round-trips. The next refresh fills them in.
#[tauri::command]
pub async fn import_opml(state: State<'_, AppState>, path: String) -> Result<ImportReport> {
    let xml = std::fs::read_to_string(&path)
        .map_err(|e| AppError::Other(format!("could not read {path}: {e}")))?;
    let entries = opml::parse_opml(&xml)?;

    let mut report = ImportReport::default();
    state.db.with(|conn| {
        for entry in &entries {
            let folder_id = match entry.folder.as_deref() {
                Some(name) => {
                    let existed = repo::find_folder_by_name(conn, name)?.is_some();
                    let id = repo::create_folder(conn, name)?;
                    if !existed {
                        report.folders_created += 1;
                    }
                    Some(id)
                }
                None => None,
            };

            match repo::insert_feed(
                conn,
                &entry.title,
                &entry.xml_url,
                entry.html_url.as_deref(),
                folder_id,
            ) {
                Ok(_) => report.feeds_added += 1,
                // Re-importing an OPML you already have is normal, not an error.
                Err(AppError::DuplicateFeed(_)) => report.feeds_skipped += 1,
                Err(e) => report.errors.push(format!("{}: {e}", entry.title)),
            }
        }
        Ok(())
    })?;

    Ok(report)
}

#[tauri::command]
pub async fn export_opml(state: State<'_, AppState>) -> Result<String> {
    state.db.with(|conn| {
        let folders = repo::list_folders(conn)?;
        let feeds = repo::list_feeds(conn)?;
        Ok(opml::build_opml(&folders, &feeds))
    })
}

/* ---- misc ---- */

#[tauri::command]
pub async fn get_ui_state(state: State<'_, AppState>, key: String) -> Result<Option<String>> {
    state.db.with(|conn| repo::get_ui_state(conn, &key))
}

#[tauri::command]
pub async fn set_ui_state(state: State<'_, AppState>, key: String, value: String) -> Result<()> {
    state.db.with(|conn| repo::set_ui_state(conn, &key, &value))
}

/// Opens a URL in the user's browser.
///
/// Only http(s) is allowed: article content is third-party data, and a
/// `file://` or custom-scheme link from a feed must not be able to make the app
/// launch arbitrary local handlers.
#[tauri::command]
pub async fn open_in_browser(app: tauri::AppHandle, url: String) -> Result<()> {
    let parsed = url::Url::parse(&url).map_err(|_| AppError::InvalidUrl(url.clone()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::InvalidUrl(format!(
            "{url} — only http and https links can be opened"
        )));
    }
    tauri_plugin_opener::OpenerExt::opener(&app)
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| AppError::Other(e.to_string()))
}
