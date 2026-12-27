//! The sync engine: fetch, parse, store, and tell the UI about it.
//!
//! Progress goes out as [`SyncEvent`]s on an [`async_channel`] the caller
//! owns, so the engine knows nothing about the window it is reporting to. The
//! futures here need a tokio runtime (reqwest and the timers use it).

mod extract;
pub mod fetch;
pub mod hn;
pub mod parse;
pub mod sanitize;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Semaphore;
use url::Url;

use crate::db::{Db, repo};
use crate::error::{AppError, Result};
use crate::models::{Feed, SyncErrorEvent, SyncEvent, SyncFeedUpdated, SyncFinished};
use crate::settings;

/// Feeds fetched at once. Enough to make a refresh feel instant on a normal
/// subscription list without opening a connection per feed.
const CONCURRENCY: usize = 6;

/// How often the scheduler wakes to check whether a sync is due. This is not
/// the sync interval — that is a user setting. See [`run_scheduler`].
const SCHEDULER_TICK: std::time::Duration = std::time::Duration::from_secs(60);

/// Where sync progress goes. Unbounded: a run sends a few events per feed, and
/// a slow reader must never hold up the sync.
pub type SyncEvents = async_channel::Sender<SyncEvent>;

/// Sends `event` if anyone is still listening. A closed channel means the UI
/// has gone away, which is no reason to stop writing to the database.
fn emit(events: &SyncEvents, event: SyncEvent) {
    let _ = events.try_send(event);
}

/// Guards against overlapping syncs — a second refresh while one is running
/// would double the requests and race on the same rows for no benefit.
#[derive(Default)]
pub struct SyncGuard(AtomicBool);

impl SyncGuard {
    /// Returns a token that clears the flag on drop, or `None` if a sync is
    /// already running.
    fn try_acquire(self: &Arc<Self>) -> Option<SyncToken> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| SyncToken(self.clone()))
    }
}

pub struct SyncToken(Arc<SyncGuard>);

impl Drop for SyncToken {
    fn drop(&mut self) {
        self.0.0.store(false, Ordering::Release);
    }
}

/// Syncs one feed. Returns how many articles were new.
///
/// Errors are returned, not emitted — the caller decides how a single feed's
/// failure is reported.
async fn sync_feed(db: &Db, feed_id: i64) -> Result<usize> {
    let (feed_url, etag, last_modified) = db.with(|conn| repo::feed_sync_state(conn, feed_id))?;
    let url = Url::parse(&feed_url).map_err(|_| AppError::InvalidUrl(feed_url.clone()))?;

    let outcome = fetch::fetch(&url, etag.as_deref(), last_modified.as_deref()).await?;

    let (bytes, etag, last_modified) = match outcome {
        // Nothing changed: record that we checked and skip the parse entirely.
        fetch::FetchOutcome::NotModified => {
            db.with(|conn| {
                repo::mark_feed_synced(conn, feed_id, etag.as_deref(), last_modified.as_deref())
            })?;
            return Ok(0);
        }
        fetch::FetchOutcome::Body {
            bytes,
            etag,
            last_modified,
            ..
        } => (bytes, etag, last_modified),
    };

    let mut parsed = parse::parse(&bytes, &url)?;

    for article in &mut parsed.articles {
        hn::enrich_article(article);
    }

    let new_count = db.with(|conn| {
        // One transaction per feed: a feed's articles land all-or-nothing, so a
        // mid-sync failure cannot leave a half-updated feed behind.
        let tx = conn.unchecked_transaction()?;
        let mut new_count = 0;
        for article in &parsed.articles {
            if repo::upsert_article(&tx, feed_id, article)? {
                new_count += 1;
            }
        }
        // Adopt the feed's own site URL if we did not have one (e.g. the feed
        // was added straight from a feed URL).
        if let Some(site_url) = parsed.site_url.as_deref() {
            tx.execute(
                "UPDATE feeds SET site_url = ?2 WHERE id = ?1 AND site_url IS NULL",
                rusqlite::params![feed_id, site_url],
            )?;
        }
        repo::mark_feed_synced(&tx, feed_id, etag.as_deref(), last_modified.as_deref())?;
        tx.commit()?;
        Ok(new_count)
    })?;

    Ok(new_count)
}

/// Syncs `feed_ids` concurrently, emitting progress as each finishes.
///
/// One feed's failure is recorded against that feed and never aborts the batch:
/// a dead subscription must not stop the other 30 from updating.
async fn sync_many(events: &SyncEvents, db: Arc<Db>, feed_ids: Vec<i64>) {
    emit(events, SyncEvent::Started);

    let semaphore = Arc::new(Semaphore::new(CONCURRENCY));
    let mut tasks = tokio::task::JoinSet::new();

    for feed_id in feed_ids {
        let db = db.clone();
        let events = events.clone();
        let semaphore = semaphore.clone();

        tasks.spawn(async move {
            // The semaphore is never closed, so acquire cannot fail.
            let _permit = semaphore.acquire().await.expect("semaphore is open");

            match sync_feed(&db, feed_id).await {
                Ok(new_count) => {
                    if let Err(error) = extract::run(&db, feed_id).await {
                        eprintln!("Could not cache full articles for feed {feed_id}: {error}");
                    }
                    emit(
                        &events,
                        SyncEvent::FeedUpdated(SyncFeedUpdated { feed_id, new_count }),
                    );
                    true
                }
                Err(error) => {
                    let message = error.to_string();
                    let _ = db.with(|conn| repo::mark_feed_error(conn, feed_id, &message));
                    emit(
                        &events,
                        SyncEvent::Error(SyncErrorEvent {
                            feed_id: Some(feed_id),
                            message,
                        }),
                    );
                    false
                }
            }
        });
    }

    let mut synced = 0;
    let mut failed = 0;
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(true) => synced += 1,
            Ok(false) => failed += 1,
            // A panicked task must not take the whole refresh with it.
            Err(join_error) => {
                failed += 1;
                emit(
                    events,
                    SyncEvent::Error(SyncErrorEvent {
                        feed_id: None,
                        message: format!("sync task failed: {join_error}"),
                    }),
                );
            }
        }
    }

    emit(
        events,
        SyncEvent::Finished(SyncFinished {
            synced_at: repo::now(),
            feeds_synced: synced,
            feeds_failed: failed,
        }),
    );
}

/// How long to leave a repeatedly-failing feed alone.
///
/// The first couple of failures are usually a blip (a flaky network, a deploy),
/// so they cost nothing. After that the wait doubles — 1h, 2h, 4h, 8h, capped at
/// 16h — which stops a dead URL from being retried 96 times a day forever. The
/// user asking for a refresh always overrides this.
fn backoff_seconds(consecutive_failures: i64) -> i64 {
    const GRACE: i64 = 3;
    if consecutive_failures < GRACE {
        return 0;
    }
    let doublings = (consecutive_failures - GRACE).min(4) as u32;
    3600 * (1i64 << doublings)
}

/// Refreshes feeds. Returns immediately if a sync is already in flight.
///
/// `force` is the difference between the user pressing `r` and the 15-minute
/// timer firing: a scheduled run skips feeds still in backoff, an asked-for one
/// tries everything.
pub async fn refresh_all(events: SyncEvents, db: Arc<Db>, guard: Arc<SyncGuard>, force: bool) {
    let Some(token) = guard.try_acquire() else {
        return;
    };

    let candidates = match db.with(repo::feed_sync_candidates) {
        Ok(candidates) => candidates,
        Err(error) => {
            emit(
                &events,
                SyncEvent::Error(SyncErrorEvent {
                    feed_id: None,
                    message: error.to_string(),
                }),
            );
            return;
        }
    };

    let now = repo::now();
    let feed_ids: Vec<i64> = candidates
        .into_iter()
        .filter(|feed| {
            if force {
                return true;
            }
            let wait = backoff_seconds(feed.consecutive_failures);
            match feed.last_attempt_at {
                Some(attempted) => now - attempted >= wait,
                None => true,
            }
        })
        .map(|feed| feed.id)
        .collect();

    sync_many(&events, db, feed_ids).await;
    drop(token);
}

/// Refreshes a single feed, bypassing the whole-run guard so one feed can be
/// retried while a full sync is running.
pub async fn refresh_feed(events: SyncEvents, db: Arc<Db>, feed_id: i64) {
    sync_many(&events, db, vec![feed_id]).await;
}

/// Subscribes to `input`, which may be a feed URL or a site to discover one on.
///
/// # Errors
///
/// [`AppError::DuplicateFeed`] if the feed is already subscribed, matched the
/// forgiving way [`repo::find_feed_by_url`] matches.
pub async fn add_feed(db: &Db, input: &str, folder_id: Option<i64>) -> Result<Feed> {
    let prepared = prepare_feed(db, input).await?;
    db.with(|conn| prepared.subscribe(conn, folder_id))
}

pub struct PreparedFeed {
    pub url: Url,
    pub title: String,
    parsed: parse::ParsedFeed,
}

impl PreparedFeed {
    pub fn article_count(&self) -> usize {
        self.parsed.articles.len()
    }

    pub fn subscribe(&self, conn: &rusqlite::Connection, folder_id: Option<i64>) -> Result<Feed> {
        let tx = conn.unchecked_transaction()?;
        let feed_id = repo::insert_feed(
            &tx,
            &self.title,
            self.url.as_str(),
            self.parsed.site_url.as_deref(),
            folder_id,
        )?;
        for article in &self.parsed.articles {
            repo::upsert_article(&tx, feed_id, article)?;
        }
        repo::mark_feed_synced(&tx, feed_id, None, None)?;
        tx.commit()?;
        repo::get_feed(conn, feed_id)
    }
}

/// Resolves and parses a subscription without changing the database.
pub async fn prepare_feed(db: &Db, input: &str) -> Result<PreparedFeed> {
    let requested = fetch::normalize_url(input)?;

    // Check what the user actually typed, before touching the network. Pasting
    // a feed you already have is a common mistake, and it deserves a plain
    // "already subscribed" rather than whatever the server happens to say about
    // a URL variant — a trailing slash the server 404s on would otherwise
    // surface as a confusing network error.
    if db
        .with(|conn| repo::find_feed_by_url(conn, requested.as_str()))?
        .is_some()
    {
        return Err(AppError::DuplicateFeed(requested.to_string()));
    }

    let (feed_url, bytes) = fetch::fetch_feed_or_discover(&requested).await?;

    // And check again once resolved: a site URL, or a redirect, can land on a
    // feed already subscribed even though what was typed did not match.
    if db
        .with(|conn| repo::find_feed_by_url(conn, feed_url.as_str()))?
        .is_some()
    {
        return Err(AppError::DuplicateFeed(feed_url.to_string()));
    }

    let mut parsed = parse::parse(&bytes, &feed_url)?;

    for article in &mut parsed.articles {
        hn::enrich_article(article);
    }

    let title = parsed
        .title
        .clone()
        .unwrap_or_else(|| feed_url.host_str().unwrap_or("untitled feed").to_string());

    Ok(PreparedFeed {
        url: feed_url,
        title,
        parsed,
    })
}

/// The background refresh loop. Never returns: spawn it on the app's tokio
/// runtime and it runs until the app exits.
///
/// Polls on a fixed tick and compares the elapsed time against the *currently
/// configured* interval, rather than sleeping for the interval itself. That way
/// changing 3h to 5m in settings takes effect within a minute instead of up to
/// three hours later, and "manual only" takes effect immediately — all without
/// a channel to signal the loop.
pub async fn run_scheduler(events: SyncEvents, db: Arc<Db>, guard: Arc<SyncGuard>) {
    let mut ticker = tokio::time::interval(SCHEDULER_TICK);
    // `interval` fires immediately; a sync racing the window's first paint
    // makes launch feel slower than it is.
    ticker.tick().await;
    let mut last_run = tokio::time::Instant::now();

    loop {
        ticker.tick().await;

        let settings = db.with(settings::load).unwrap_or_default();
        let Some(interval) = settings.sync_interval() else {
            continue; // manual only
        };
        if last_run.elapsed() < interval {
            continue;
        }

        last_run = tokio::time::Instant::now();
        // Scheduled, so feeds in backoff are left alone.
        refresh_all(events.clone(), db.clone(), guard.clone(), false).await;
    }
}

#[cfg(test)]
mod event_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_healthy_or_briefly_flaky_feed_is_never_held_back() {
        // A blip must not delay the next scheduled run.
        for failures in 0..3 {
            assert_eq!(backoff_seconds(failures), 0, "{failures} failures");
        }
    }

    #[test]
    fn backoff_doubles_then_stops_at_16h() {
        assert_eq!(backoff_seconds(3), 3600);
        assert_eq!(backoff_seconds(4), 2 * 3600);
        assert_eq!(backoff_seconds(5), 4 * 3600);
        assert_eq!(backoff_seconds(6), 8 * 3600);
        assert_eq!(backoff_seconds(7), 16 * 3600);
        // Capped: a feed dead for a month is still retried within a day, and
        // the shift can never overflow.
        assert_eq!(backoff_seconds(8), 16 * 3600);
        assert_eq!(backoff_seconds(1000), 16 * 3600);
    }

    #[test]
    fn the_guard_admits_one_sync_at_a_time() {
        let guard = Arc::new(SyncGuard::default());
        let first = guard.try_acquire();
        assert!(first.is_some());
        assert!(
            guard.try_acquire().is_none(),
            "a second sync must be refused"
        );

        drop(first);
        assert!(guard.try_acquire().is_some(), "the guard clears on drop");
    }
}
