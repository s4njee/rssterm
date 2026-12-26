//! `AppModel`: everything the window shows, over rss-core (plan-gpui.md §4). The Svelte
//! store's job: folders, feeds and counts, the filter, the list and its selection, and sync
//! status. Views observe it; database work runs on GPUI's background executor.
//!
//! Like the Tauri app, opening an article is what reads it, and toggles are optimistic: the
//! model changes at once and the write follows; a failed write reloads from the database.

use std::sync::Arc;

use async_channel::Receiver;
use gpui::{AppContext as _, Context, EventEmitter, Task};
use rss_core::db::{Db, repo};
use rss_core::error::{AppError, Result};
use rss_core::models::{
    ArticleFull, ArticleListItem, Feed, Filter, Folder, SyncEvent, UnreadSummary,
};
use rss_core::settings;
use std::future::Future;

use crate::runtime::Syncer;

/// A piece of database work for the model's queue.
type Job = Box<dyn FnOnce(&Db) + Send>;

/// The `ui_state` keys, shared with the Tauri app so both reopen where you left off.
const KEY_FILTER: &str = "activeFilter";
const KEY_SELECTED: &str = "selectedArticleId";
const KEY_UNREAD_ONLY: &str = "unreadOnly";

/// Launching syncs only if the last sync is at least this old (seconds), as the Tauri app.
const STARTUP_SYNC_AFTER: i64 = 5 * 60;
/// Sync reports each feed as it lands; the list reloads at most this often while they do.
const RELOAD_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// What the sidebar's sync section shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyncStatus {
    pub running: bool,
    /// Feeds reported so far in the running sync, done or failed.
    pub reported: usize,
    /// Unix seconds of the last finished sync (or the newest feed's, before one runs).
    pub last: Option<i64>,
    /// The configured interval in seconds; `None` for manual only.
    pub interval: Option<i64>,
}

/// Sent when the selection moves, so the list can scroll to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionMoved(pub usize);

pub struct AppModel {
    /// The model's database work, run in order by one background task: a write and the read
    /// after it (star, then show Starred) can't pass each other.
    jobs: async_channel::Sender<Job>,
    _worker: Task<()>,
    syncer: Option<Arc<Syncer>>,

    pub folders: Vec<Folder>,
    pub feeds: Vec<Feed>,
    pub summary: UnreadSummary,

    pub filter: Filter,
    /// The `u` toggle: hide read articles (the selected one stays).
    pub unread_only: bool,
    /// The whole match of the current filter, newest first. The list draws only what shows.
    pub rows: Vec<ArticleListItem>,
    pub selected: Option<usize>,
    selected_id: Option<i64>,
    /// The selected article in full, for the reader.
    pub article: Option<ArticleFull>,

    pub sync: SyncStatus,
    /// The last thing that went wrong, for the status bar.
    pub error: Option<String>,
    /// Whether the first load has finished.
    pub loaded: bool,

    list_generation: u64,
    _list_load: Option<Task<()>>,
    _article_load: Option<Task<()>>,
    reload_scheduled: bool,
    _events: Option<Task<()>>,
}

impl EventEmitter<SelectionMoved> for AppModel {}

impl AppModel {
    /// A model over `db`, loading in the background. `syncer` is `None` in tests; `events`
    /// are the sync engine's reports.
    pub fn new(
        db: Arc<Db>,
        syncer: Option<Arc<Syncer>>,
        events: Option<Receiver<SyncEvent>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = events.map(|events| {
            cx.spawn(async move |this, cx| {
                while let Ok(first) = events.recv().await {
                    // Everything already waiting goes in one update, one repaint.
                    let mut batch = vec![first];
                    while let Ok(more) = events.try_recv() {
                        batch.push(more);
                    }
                    let alive = this.update(cx, |model, cx| {
                        for event in batch {
                            model.on_sync_event(event, cx);
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
        });
        let (jobs, queue) = async_channel::unbounded::<Job>();
        let worker = cx.background_spawn(async move {
            while let Ok(job) = queue.recv().await {
                job(&db);
            }
        });
        let mut model = Self {
            jobs,
            _worker: worker,
            syncer,
            folders: Vec::new(),
            feeds: Vec::new(),
            summary: UnreadSummary::default(),
            filter: Filter::All,
            unread_only: false,
            rows: Vec::new(),
            selected: None,
            selected_id: None,
            article: None,
            sync: SyncStatus::default(),
            error: None,
            loaded: false,
            list_generation: 0,
            _list_load: None,
            _article_load: None,
            reload_scheduled: false,
            _events: events,
        };
        model.load(cx);
        model
    }

    /// Runs `f` on the queue; the result arrives when every job queued before it has run.
    fn db<T, F>(&self, f: F) -> impl Future<Output = Result<T>> + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(&rusqlite::Connection) -> Result<T> + Send + 'static,
    {
        let (reply, answer) = async_channel::bounded(1);
        let queued = self.jobs.try_send(Box::new(move |db: &Db| {
            let _ = reply.try_send(db.with(f));
        }));
        async move {
            if queued.is_err() {
                return Err(AppError::Other("the database queue has stopped".into()));
            }
            answer
                .recv()
                .await
                .unwrap_or_else(|_| Err(AppError::Other("the database queue has stopped".into())))
        }
    }

    /// Reads the saved filter and selection, then everything else.
    fn load(&mut self, cx: &mut Context<Self>) {
        let task = self.db(|conn| {
            let filter = repo::get_ui_state(conn, KEY_FILTER)?
                .and_then(|json| serde_json::from_str::<Filter>(&json).ok());
            let selected =
                repo::get_ui_state(conn, KEY_SELECTED)?.and_then(|id| id.parse::<i64>().ok());
            let unread_only = repo::get_ui_state(conn, KEY_UNREAD_ONLY)?.as_deref() == Some("true");
            let interval = settings::load(conn)?
                .sync_interval()
                .map(|d| d.as_secs() as i64);
            Ok((filter, selected, unread_only, interval))
        });
        cx.spawn(async move |this, cx| {
            let saved = task.await;
            this.update(cx, |model, cx| {
                match saved {
                    Ok((filter, selected, unread_only, interval)) => {
                        model.filter = filter.unwrap_or(Filter::All);
                        model.selected_id = selected;
                        model.unread_only = unread_only;
                        model.sync.interval = interval;
                    }
                    Err(e) => model.error = Some(e.to_string()),
                }
                model.reload_sidebar(cx);
                model.reload_list(cx);
            })
            .ok();
        })
        .detach();
    }

    /* ---------------- loading ---------------- */

    /// Folders, feeds and the three totals.
    pub fn reload_sidebar(&mut self, cx: &mut Context<Self>) {
        let task = self.db(|conn| {
            Ok((
                repo::list_folders(conn)?,
                repo::list_feeds(conn)?,
                repo::unread_summary(conn)?,
            ))
        });
        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            this.update(cx, |model, cx| {
                match loaded {
                    Ok((folders, feeds, summary)) => {
                        let first = !model.loaded;
                        model.folders = folders;
                        model.feeds = feeds;
                        model.summary = summary;
                        if model.sync.last.is_none() {
                            model.sync.last = model.newest_sync();
                        }
                        if first {
                            model.loaded = true;
                            model.startup_sync();
                        }
                    }
                    Err(e) => model.error = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The list for the current filter. A newer load replaces an older one still running.
    pub fn reload_list(&mut self, cx: &mut Context<Self>) {
        self.list_generation += 1;
        let generation = self.list_generation;
        let (filter, unread_only) = (self.filter, self.unread_only);
        let keep_id = self.unread_only.then_some(self.selected_id).flatten();
        let task = self.db(move |conn| {
            let query = repo::ListQuery {
                filter,
                search: None,
                unread_only,
                keep_id,
            };
            // SQLite reads a negative limit as none: the whole match, drawn lazily.
            repo::list_articles(conn, query, -1, 0)
        });
        self._list_load = Some(cx.spawn(async move |this, cx| {
            let rows = task.await;
            this.update(cx, |model, cx| {
                if generation != model.list_generation {
                    return;
                }
                match rows {
                    Ok(rows) => model.set_rows(rows, cx),
                    Err(e) => model.error = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn set_rows(&mut self, rows: Vec<ArticleListItem>, cx: &mut Context<Self>) {
        self.rows = rows;
        let before = self.selected;
        self.selected = self
            .selected_id
            .and_then(|id| self.rows.iter().position(|row| row.id == id));
        if self.selected.is_none() {
            self.selected_id = None;
            self.article = None;
        }
        if let Some(ix) = self.selected
            && before != self.selected
        {
            if let Some(id) = self.selected_id
                && self.article.as_ref().is_none_or(|a| a.id != id)
            {
                self.load_article(id, cx);
            }
            cx.emit(SelectionMoved(ix));
        }
    }

    /// Reloads soon, once, however many feeds report in the meantime.
    fn schedule_reload(&mut self, cx: &mut Context<Self>) {
        if self.reload_scheduled {
            return;
        }
        self.reload_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_EVERY).await;
            this.update(cx, |model, cx| {
                model.reload_scheduled = false;
                model.reload_sidebar(cx);
                model.reload_list(cx);
            })
            .ok();
        })
        .detach();
    }

    /* ---------------- sync ---------------- */

    pub fn on_sync_event(&mut self, event: SyncEvent, cx: &mut Context<Self>) {
        match event {
            SyncEvent::Started => {
                self.sync.running = true;
                self.sync.reported = 0;
            }
            SyncEvent::FeedUpdated(update) => {
                self.sync.reported += 1;
                if update.new_count > 0 {
                    self.schedule_reload(cx);
                }
            }
            SyncEvent::Error(error) => {
                if error.feed_id.is_some() {
                    self.sync.reported += 1;
                } else {
                    self.error = Some(error.message);
                }
            }
            SyncEvent::Finished(done) => {
                self.sync.running = false;
                self.sync.last = Some(done.synced_at);
                // Errors live on the feeds; the sidebar's failing count comes from them.
                self.reload_sidebar(cx);
                self.reload_list(cx);
            }
        }
        cx.notify();
    }

    /// `r`: sync every feed now.
    pub fn refresh_all(&mut self, cx: &mut Context<Self>) {
        if let Some(syncer) = &self.syncer {
            syncer.refresh_all();
        }
        cx.notify();
    }

    fn startup_sync(&mut self) {
        let stale = self
            .sync
            .last
            .is_none_or(|last| crate::format::now() - last > STARTUP_SYNC_AFTER);
        if stale
            && !self.feeds.is_empty()
            && let Some(syncer) = &self.syncer
        {
            syncer.refresh_all();
        }
    }

    fn newest_sync(&self) -> Option<i64> {
        self.feeds.iter().filter_map(|f| f.last_synced_at).max()
    }

    /// Feeds whose last sync failed.
    pub fn failing(&self) -> usize {
        self.feeds.iter().filter(|f| f.last_error.is_some()).count()
    }

    /* ---------------- filter ---------------- */

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if filter == self.filter {
            return;
        }
        self.filter = filter;
        self.selected = None;
        self.selected_id = None;
        self.article = None;
        self.save_view(cx);
        self.reload_list(cx);
        cx.notify();
    }

    /// The sidebar's Views: All feeds and Unread are the All filter without and with `u`.
    pub fn set_view(&mut self, filter: Filter, unread_only: bool, cx: &mut Context<Self>) {
        let changed = self.unread_only != unread_only;
        self.unread_only = unread_only;
        if filter != self.filter {
            self.set_filter(filter, cx);
        } else if changed {
            self.save_view(cx);
            self.reload_list(cx);
            cx.notify();
        }
    }

    pub fn toggle_unread_only(&mut self, cx: &mut Context<Self>) {
        self.unread_only = !self.unread_only;
        self.save_view(cx);
        self.reload_list(cx);
        cx.notify();
    }

    /// Up one level: a feed goes to its folder, anything else to All feeds.
    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        let up = match self.filter {
            Filter::Feed { id } => self
                .feed(id)
                .and_then(|f| f.folder_id)
                .map_or(Filter::All, |id| Filter::Folder { id }),
            _ => Filter::All,
        };
        self.set_filter(up, cx);
    }

    pub fn set_folder_collapsed(&mut self, id: i64, collapsed: bool, cx: &mut Context<Self>) {
        if let Some(folder) = self.folders.iter_mut().find(|f| f.id == id) {
            folder.collapsed = collapsed;
        }
        self.write(cx, move |conn| {
            repo::set_folder_collapsed(conn, id, collapsed)
        });
        cx.notify();
    }

    fn save_view(&self, cx: &mut Context<Self>) {
        let filter = serde_json::to_string(&self.filter).unwrap_or_default();
        let unread_only = self.unread_only.to_string();
        self.write(cx, move |conn| {
            repo::set_ui_state(conn, KEY_FILTER, &filter)?;
            repo::set_ui_state(conn, KEY_UNREAD_ONLY, &unread_only)
        });
    }

    pub fn feed(&self, id: i64) -> Option<&Feed> {
        self.feeds.iter().find(|f| f.id == id)
    }

    pub fn folder(&self, id: i64) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    /* ---------------- selection ---------------- */

    pub fn selected_row(&self) -> Option<&ArticleListItem> {
        self.selected.and_then(|ix| self.rows.get(ix))
    }

    /// Opens row `ix`: selects it, remembers it, and marks it read.
    pub fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix) else {
            return;
        };
        let id = row.id;
        self.selected = Some(ix);
        self.selected_id = Some(id);
        self.write(cx, move |conn| {
            repo::set_ui_state(conn, KEY_SELECTED, &id.to_string())
        });
        self.set_read(ix, true, cx);
        self.load_article(id, cx);
        cx.emit(SelectionMoved(ix));
        cx.notify();
    }

    fn load_article(&mut self, id: i64, cx: &mut Context<Self>) {
        let task = self.db(move |conn| repo::get_article(conn, id));
        self._article_load = Some(cx.spawn(async move |this, cx| {
            let article = task.await;
            this.update(cx, |model, cx| {
                if model.selected_id == Some(id) {
                    model.article = article.ok();
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// `j`/`k`: clamped at both ends; with nothing selected, down starts at the top and up at
    /// the bottom.
    pub fn move_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.rows.len();
        if len == 0 {
            return;
        }
        let next = match self.selected {
            None if delta >= 0 => 0,
            None => len - 1,
            Some(ix) => ix.saturating_add_signed(delta).min(len - 1),
        };
        if Some(next) != self.selected {
            self.select(next, cx);
        }
    }

    /// `gg`.
    pub fn select_first(&mut self, cx: &mut Context<Self>) {
        if !self.rows.is_empty() {
            self.select(0, cx);
        }
    }

    /// `G`.
    pub fn select_last(&mut self, cx: &mut Context<Self>) {
        if let Some(last) = self.rows.len().checked_sub(1) {
            self.select(last, cx);
        }
    }

    /* ---------------- flags ---------------- */

    /// `m`.
    pub fn toggle_read(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected
            && let Some(read) = self.rows.get(ix).map(|r| !r.is_read)
        {
            self.set_read(ix, read, cx);
            cx.notify();
        }
    }

    /// `s`.
    pub fn toggle_star(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|ix| self.rows.get_mut(ix)) else {
            return;
        };
        row.is_starred = !row.is_starred;
        self.summary.starred += if row.is_starred { 1 } else { -1 };
        let (id, on) = (row.id, row.is_starred);
        if let Some(article) = self.article.as_mut().filter(|a| a.id == id) {
            article.is_starred = on;
        }
        self.write(cx, move |conn| repo::toggle_star(conn, id).map(drop));
        cx.notify();
    }

    /// `d`.
    pub fn toggle_saved(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected.and_then(|ix| self.rows.get_mut(ix)) else {
            return;
        };
        row.is_saved = !row.is_saved;
        self.summary.saved += if row.is_saved { 1 } else { -1 };
        let (id, on) = (row.id, row.is_saved);
        if let Some(article) = self.article.as_mut().filter(|a| a.id == id) {
            article.is_saved = on;
        }
        self.write(cx, move |conn| repo::toggle_saved(conn, id).map(drop));
        cx.notify();
    }

    fn set_read(&mut self, ix: usize, read: bool, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get_mut(ix) else {
            return;
        };
        if row.is_read == read {
            return;
        }
        row.is_read = read;
        let (id, feed_id) = (row.id, row.feed_id);
        if let Some(article) = self.article.as_mut().filter(|a| a.id == id) {
            article.is_read = read;
        }
        let delta = if read { -1 } else { 1 };
        self.summary.total += delta;
        if let Some(feed) = self.feeds.iter_mut().find(|f| f.id == feed_id) {
            feed.unread_count += delta;
            if let Some(folder_id) = feed.folder_id
                && let Some(folder) = self.folders.iter_mut().find(|f| f.id == folder_id)
            {
                folder.unread_count += delta;
            }
        }
        self.write(cx, move |conn| repo::set_read(conn, &[id], read));
    }

    /// Writes in the background. On failure the model reloads, which undoes the optimistic
    /// change, and the status bar says what happened.
    fn write(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&rusqlite::Connection) -> Result<()> + Send + 'static,
    ) {
        let task = self.db(f);
        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await {
                this.update(cx, |model, cx| {
                    model.error = Some(e.to_string());
                    model.reload_sidebar(cx);
                    model.reload_list(cx);
                })
                .ok();
            }
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
