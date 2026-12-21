//! Every SQL statement in the app lives here. Callers pass a `&Connection`
//! (see [`crate::db::Db::with`]) and get domain types back.
//!
//! # Missing rows
//!
//! Whether an unknown id is an error depends on what the caller asked for, and
//! the split is deliberate rather than an oversight:
//!
//! - **Reads and edits report [`AppError::NotFound`].** The user asked to see or
//!   change a specific thing; if it is gone, saying "done" is a lie and the UI
//!   silently reverts with no explanation.
//! - **Deletes and UI-state writes stay silent.** Both are idempotent — a feed
//!   that is already gone is in the state the caller wanted, and a collapse flag
//!   on a vanished folder is not worth an error. Reporting these would make the
//!   ordinary race of acting on a stale sidebar look like a failure.

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use crate::error::{AppError, Result};
use crate::models::{ArticleFull, ArticleListItem, Feed, Filter, Folder, UnreadSummary};

/// Current wall-clock time as a Unix timestamp in seconds.
///
/// Every timestamp column in the schema is stored in this form, so callers
/// writing one by hand should use this rather than reaching for chrono.
pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Runs an UPDATE that is expected to hit exactly one row.
///
/// Turns "no rows matched" into [`AppError::NotFound`], for the edits that the
/// module header says must report a missing id rather than claim success.
fn update_one(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<()> {
    if conn.execute(sql, params)? == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Neutralize LIKE wildcards typed into the search box, so `50%` searches for
/// the literal text rather than matching everything.
fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/* ---------------- folders ---------------- */

/// Every folder in sidebar order, each carrying its own unread count.
///
/// The count is rolled up per folder in SQL so the sidebar never has to fetch
/// feeds to render a badge. Returns an empty vec when no folders exist —
/// uncategorized feeds live outside folders and are not represented here.
pub fn list_folders(conn: &Connection) -> Result<Vec<Folder>> {
    let mut stmt = conn.prepare(
        "SELECT fo.id, fo.name, fo.collapsed, fo.sort_order,
                (SELECT count(*) FROM articles a
                   JOIN feeds fe ON fe.id = a.feed_id
                  WHERE fe.folder_id = fo.id AND a.is_read = 0)
         FROM folders fo
         ORDER BY fo.sort_order, fo.name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Folder {
            id: row.get(0)?,
            name: row.get(1)?,
            collapsed: row.get(2)?,
            sort_order: row.get(3)?,
            unread_count: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Returns the id of a folder called `name`, creating it if there is not one.
///
/// Matching is case-insensitive, so importing an OPML twice does not leave you
/// with `News` and `news` side by side. New folders sort to the end.
///
/// # Errors
///
/// [`AppError::Other`] if `name` is empty once trimmed.
pub fn create_folder(conn: &Connection, name: &str) -> Result<i64> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Other("folder name cannot be empty".into()));
    }
    // Folders are a flat list the user curates; reuse rather than duplicate.
    if let Some(id) = find_folder_by_name(conn, name)? {
        return Ok(id);
    }
    let next: i64 = conn.query_row(
        "SELECT coalesce(max(sort_order) + 1, 0) FROM folders",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO folders (name, sort_order) VALUES (?1, ?2)",
        params![name, next],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Looks up a folder id by name, case-insensitively and ignoring surrounding
/// whitespace.
///
/// Returns `None` when there is no such folder; a missing folder is an ordinary
/// answer here, not an error.
pub fn find_folder_by_name(conn: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM folders WHERE name = ?1 COLLATE NOCASE",
            params![name.trim()],
            |r| r.get(0),
        )
        .optional()?)
}

/// Persists whether a folder is folded shut in the sidebar, so the tree looks
/// the same next launch.
///
/// A missing `id` updates nothing and is not reported as an error.
pub fn set_folder_collapsed(conn: &Connection, id: i64, collapsed: bool) -> Result<()> {
    conn.execute(
        "UPDATE folders SET collapsed = ?2 WHERE id = ?1",
        params![id, collapsed],
    )?;
    Ok(())
}

/// Renames a folder, trimming the new name first.
///
/// Refuses a name another folder already holds, matched the same
/// case-insensitive way [`create_folder`] matches. Without that check the two
/// disagree: `create_folder` reuses `News` for `news`, while a rename could sit
/// a second `news` beside it — after which [`find_folder_by_name`] returns
/// whichever row SQLite happens to pick, and an OPML import files feeds into the
/// wrong one.
///
/// Renaming a folder to its own name in different case is allowed, since that is
/// a correction rather than a collision.
///
/// # Errors
///
/// - [`AppError::Other`] if `name` is empty once trimmed, or another folder
///   already has it.
/// - [`AppError::NotFound`] if no folder has that id.
pub fn rename_folder(conn: &Connection, id: i64, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Other("folder name cannot be empty".into()));
    }
    if let Some(existing) = find_folder_by_name(conn, name)? {
        if existing != id {
            return Err(AppError::Other(format!(
                "a folder called {name} already exists"
            )));
        }
    }
    update_one(
        conn,
        "UPDATE folders SET name = ?2 WHERE id = ?1",
        params![id, name],
    )
}

/// Deletes the folder. Its feeds survive and become uncategorized
/// (`folder_id` is `ON DELETE SET NULL`).
pub fn delete_folder(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM folders WHERE id = ?1", params![id])?;
    Ok(())
}

/* ---------------- feeds ---------------- */

const FEED_COLUMNS: &str = "fe.id, fe.folder_id, fe.title, fe.feed_url, fe.site_url,
     fe.last_synced_at, fe.last_error, fe.sort_order,
     (SELECT count(*) FROM articles a WHERE a.feed_id = fe.id AND a.is_read = 0)";

fn map_feed(row: &rusqlite::Row) -> rusqlite::Result<Feed> {
    Ok(Feed {
        id: row.get(0)?,
        folder_id: row.get(1)?,
        title: row.get(2)?,
        feed_url: row.get(3)?,
        site_url: row.get(4)?,
        last_synced_at: row.get(5)?,
        last_error: row.get(6)?,
        sort_order: row.get(7)?,
        unread_count: row.get(8)?,
    })
}

/// Every feed in sidebar order, regardless of folder, each with its unread
/// count.
///
/// The sidebar groups these by `folder_id` itself rather than querying per
/// folder, so one call is enough to draw the whole tree.
pub fn list_feeds(conn: &Connection) -> Result<Vec<Feed>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {FEED_COLUMNS} FROM feeds fe ORDER BY fe.sort_order, fe.title"
    ))?;
    let rows = stmt.query_map([], map_feed)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// One feed, with the same unread count [`list_feeds`] would give it.
///
/// # Errors
///
/// [`AppError::NotFound`] if no feed has that id — typically because it was
/// removed while a stale id was still on screen.
pub fn get_feed(conn: &Connection, id: i64) -> Result<Feed> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {FEED_COLUMNS} FROM feeds fe WHERE fe.id = ?1"
    ))?;
    stmt.query_row(params![id], map_feed)
        .optional()?
        .ok_or(AppError::NotFound)
}

/// A key for deciding whether two feed URLs are the same subscription.
///
/// Folds only the differences that are never meaningful: case in the scheme and
/// host, which the spec says are case-insensitive, a trailing slash on the path,
/// the fragment, which is not sent to the server at all, and a port that is the
/// scheme's default anyway (`https://x:443/` is `https://x/`). Any other port is
/// kept: a self-hosted reader on `:8080` is not the site on `:443`.
///
/// Deliberately keeps the query string, since plenty of feeds live at
/// `?format=rss`, and deliberately does *not* fold `http` into `https` or strip
/// `www.` — those can genuinely be different servers, and a redirect to the
/// canonical URL is already followed at fetch time, so the stored URL is usually
/// the resolved one anyway.
fn feed_url_key(feed_url: &str) -> String {
    let Ok(url) = url::Url::parse(feed_url.trim()) else {
        // Not a URL we can reason about; fall back to comparing it literally.
        return feed_url.trim().to_string();
    };
    // Url::parse has already lowercased the scheme and host, and `port()` is
    // `None` when the port is the scheme's default.
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!(
        "{}://{}{}{}{}",
        url.scheme(),
        url.host_str().unwrap_or_default(),
        port,
        url.path().trim_end_matches('/'),
        query
    )
}

/// Looks up the feed already subscribed to `feed_url`, if there is one.
///
/// Matching is by [`feed_url_key`] rather than byte-for-byte, so re-adding a
/// feed with a trailing slash or a shouted hostname is recognised as the
/// duplicate it is instead of quietly subscribing twice.
///
/// Returns `None` when the feed is unknown, which is how the add-feed flow tells
/// "new" from "already subscribed".
pub fn find_feed_by_url(conn: &Connection, feed_url: &str) -> Result<Option<i64>> {
    // Exact match first: the overwhelmingly common case, and one index lookup.
    let exact: Option<i64> = conn
        .query_row(
            "SELECT id FROM feeds WHERE feed_url = ?1",
            params![feed_url],
            |r| r.get(0),
        )
        .optional()?;
    if exact.is_some() {
        return Ok(exact);
    }

    // Otherwise compare keys. A subscription list is tens of rows, so scanning
    // it costs nothing and avoids storing a second, derived column.
    let key = feed_url_key(feed_url);
    let mut stmt = conn.prepare("SELECT id, feed_url FROM feeds")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, stored) = row?;
        if feed_url_key(&stored) == key {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Subscribes to a new feed and returns its id.
///
/// `site_url` is the human-facing homepage, and `folder_id` of `None` leaves
/// the feed uncategorized at the top level. New feeds sort to the end.
///
/// # Errors
///
/// [`AppError::DuplicateFeed`] if `feed_url` is already subscribed — adding the
/// same feed twice is a mistake worth surfacing, not a silent no-op.
pub fn insert_feed(
    conn: &Connection,
    title: &str,
    feed_url: &str,
    site_url: Option<&str>,
    folder_id: Option<i64>,
) -> Result<i64> {
    if find_feed_by_url(conn, feed_url)?.is_some() {
        return Err(AppError::DuplicateFeed(feed_url.to_string()));
    }
    let next: i64 = conn.query_row(
        "SELECT coalesce(max(sort_order) + 1, 0) FROM feeds",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO feeds (folder_id, title, feed_url, site_url, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![folder_id, title, feed_url, site_url, next],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Unsubscribes from a feed and destroys everything it brought with it.
///
/// All of the feed's articles go too, including starred and saved ones — there
/// is no orphan store to fall back on, so this is not recoverable. A missing
/// `id` is a no-op rather than an error.
pub fn remove_feed(conn: &Connection, id: i64) -> Result<()> {
    // Articles go with it via ON DELETE CASCADE.
    conn.execute("DELETE FROM feeds WHERE id = ?1", params![id])?;
    Ok(())
}

/// Overrides the title a feed shows in the sidebar.
///
/// The new title sticks: syncing does not write the title back from the feed
/// document, so a rename survives future fetches.
///
/// # Errors
///
/// - [`AppError::Other`] if `title` is empty once trimmed.
/// - [`AppError::NotFound`] if no feed has that id.
pub fn rename_feed(conn: &Connection, id: i64, title: &str) -> Result<()> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Other("feed title cannot be empty".into()));
    }
    update_one(
        conn,
        "UPDATE feeds SET title = ?2 WHERE id = ?1",
        params![id, title],
    )
}

/// Files a feed under a different folder, or under none.
///
/// Passing `None` for `folder_id` moves it back out to the uncategorized top
/// level — the same state a feed lands in when its folder is deleted.
///
/// # Errors
///
/// [`AppError::NotFound`] if no feed has that id. A `folder_id` that does not
/// exist is refused by the foreign key instead.
pub fn move_feed(conn: &Connection, id: i64, folder_id: Option<i64>) -> Result<()> {
    update_one(
        conn,
        "UPDATE feeds SET folder_id = ?2 WHERE id = ?1",
        params![id, folder_id],
    )
}

/// Conditional-GET validators, read before each fetch.
///
/// Returns the feed URL along with its stored `ETag` and `Last-Modified`, to be
/// sent back as `If-None-Match` / `If-Modified-Since` so an unchanged feed
/// costs a 304 rather than a full download. Either validator is `None` when the
/// server never supplied one, or before the first successful sync.
///
/// # Errors
///
/// Fails rather than returning `None` if the feed does not exist; the scheduler
/// only ever calls this with ids it just read.
pub fn feed_sync_state(
    conn: &Connection,
    id: i64,
) -> Result<(String, Option<String>, Option<String>)> {
    Ok(conn.query_row(
        "SELECT feed_url, etag, last_modified FROM feeds WHERE id = ?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

/// Records a successful fetch: stamps both timestamps, clears any stored error
/// and resets the failure count so backoff starts fresh.
///
/// `etag` and `last_modified` are whatever the response carried, and are stored
/// verbatim for the next conditional GET; pass `None` when the server sent
/// neither.
pub fn mark_feed_synced(
    conn: &Connection,
    id: i64,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<()> {
    let now = now();
    conn.execute(
        "UPDATE feeds SET last_synced_at = ?2, last_attempt_at = ?2, last_error = NULL,
                etag = ?3, last_modified = ?4, consecutive_failures = 0
         WHERE id = ?1",
        params![id, now, etag, last_modified],
    )?;
    Ok(())
}

/// Records a failed fetch: stores `error` for display and advances the failure
/// count that backoff is derived from.
pub fn mark_feed_error(conn: &Connection, id: i64, error: &str) -> Result<()> {
    // last_synced_at is left alone: the feed's content is still as fresh as
    // its last success, and "synced 4m ago" should not advance on a failure.
    // last_attempt_at does advance — that is what backoff is measured from.
    conn.execute(
        "UPDATE feeds SET last_error = ?2, last_attempt_at = ?3,
                consecutive_failures = consecutive_failures + 1
         WHERE id = ?1",
        params![id, error, now()],
    )?;
    Ok(())
}

/// What the scheduler needs to decide whether a feed is worth trying.
pub struct FeedSyncCandidate {
    pub id: i64,
    pub consecutive_failures: i64,
    pub last_attempt_at: Option<i64>,
}

/// Every feed's backoff state, for the scheduler to filter.
///
/// Deliberately unfiltered: the backoff policy lives in the scheduler, not in
/// SQL, so it can change without a migration. `last_attempt_at` is `None` for a
/// feed that has never been tried, which the caller should treat as due now.
pub fn feed_sync_candidates(conn: &Connection) -> Result<Vec<FeedSyncCandidate>> {
    let mut stmt =
        conn.prepare("SELECT id, consecutive_failures, last_attempt_at FROM feeds ORDER BY id")?;
    let rows = stmt.query_map([], |row| {
        Ok(FeedSyncCandidate {
            id: row.get(0)?,
            consecutive_failures: row.get(1)?,
            last_attempt_at: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/* ---------------- articles ---------------- */

/// What the list pane is currently showing: a filter, an optional search, and
/// whether read articles are hidden.
#[derive(Debug, Clone, Copy)]
pub struct ListQuery<'a> {
    pub filter: Filter,
    pub search: Option<&'a str>,
    /// The list header's `--unread` flag.
    pub unread_only: bool,
    /// Show this article even when `unread_only` would hide it.
    ///
    /// Opening an article marks it read, so without this the row you are
    /// reading disappears out from under you on the next reload — taking the
    /// reader pane and your place in the list with it.
    pub keep_id: Option<i64>,
}

/// The `WHERE` clause shared by the list and its count.
///
/// Built once so the two can never disagree about what "the current list" is —
/// a count that does not match the rows is worse than no count at all.
fn list_where(query: ListQuery, args: &mut Vec<Value>) -> String {
    let mut sql = String::new();

    match query.filter {
        Filter::All => sql.push_str("1 = 1"),
        Filter::Starred => sql.push_str("a.is_starred = 1"),
        Filter::Saved => sql.push_str("a.is_saved = 1"),
        Filter::Feed { id } => {
            sql.push_str("a.feed_id = ?");
            args.push(id.into());
        }
        Filter::Folder { id } => {
            sql.push_str("fe.folder_id = ?");
            args.push(id.into());
        }
    }

    if query.unread_only {
        match query.keep_id {
            Some(id) => {
                sql.push_str(" AND (a.is_read = 0 OR a.id = ?)");
                args.push(id.into());
            }
            None => sql.push_str(" AND a.is_read = 0"),
        }
    }

    let search = query.search.map(str::trim).filter(|q| !q.is_empty());
    if let Some(q) = search {
        // Search spans the article title and its feed's name, per the handoff.
        sql.push_str(" AND (a.title LIKE ? ESCAPE '\\' OR fe.title LIKE ? ESCAPE '\\')");
        let pattern = format!("%{}%", escape_like(q));
        args.push(pattern.clone().into());
        args.push(pattern.into());
    }

    sql
}

/// One page of the list pane, newest first.
///
/// Ordering is `published_at DESC, a.id DESC`, and the id tiebreak is what
/// makes `limit`/`offset` paging safe: feeds routinely publish a batch under
/// one timestamp, and without it rows could shuffle between pages and be shown
/// twice or skipped. An empty vec means the offset is past the end.
pub fn list_articles(
    conn: &Connection,
    query: ListQuery,
    limit: i64,
    offset: i64,
) -> Result<Vec<ArticleListItem>> {
    let mut args: Vec<Value> = Vec::new();
    let mut sql = format!(
        "SELECT a.id, a.feed_id, fe.title, a.title, a.published_at,
                a.is_read, a.is_starred, a.is_saved
         FROM articles a JOIN feeds fe ON fe.id = a.feed_id
         WHERE {}",
        list_where(query, &mut args)
    );

    // id breaks ties so paging is stable when timestamps collide (feeds often
    // publish a whole batch with one timestamp).
    sql.push_str(" ORDER BY a.published_at DESC, a.id DESC LIMIT ? OFFSET ?");
    args.push(limit.into());
    args.push(offset.into());

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |row| {
        Ok(ArticleListItem {
            id: row.get(0)?,
            feed_id: row.get(1)?,
            feed_title: row.get(2)?,
            title: row.get(3)?,
            published_at: row.get(4)?,
            is_read: row.get(5)?,
            is_starred: row.get(6)?,
            is_saved: row.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// How many articles the current list has in total, for the status bar's
/// `x of N`. Counting in SQL keeps N honest when only one page is loaded.
pub fn count_articles(conn: &Connection, query: ListQuery) -> Result<i64> {
    let mut args: Vec<Value> = Vec::new();
    let sql = format!(
        "SELECT count(*) FROM articles a JOIN feeds fe ON fe.id = a.feed_id WHERE {}",
        list_where(query, &mut args)
    );
    Ok(conn.query_row(&sql, params_from_iter(args), |r| r.get(0))?)
}

/// The full article for the reader pane, with its feed and folder names joined
/// in for the header.
///
/// `folder_name` is `None` for an uncategorized feed. Reading does not mark
/// anything read — that is a separate [`set_read`] call, so opening the reader
/// on a stale id cannot quietly consume an unread.
///
/// # Errors
///
/// [`AppError::NotFound`] if the article is gone, e.g. pruned or removed with
/// its feed while its id was still selected.
pub fn get_article(conn: &Connection, id: i64) -> Result<ArticleFull> {
    conn.query_row(
        "SELECT a.id, a.feed_id, fe.title, fo.name, a.title, a.url, a.author,
                a.published_at, a.content_html, a.summary,
                a.is_read, a.is_starred, a.is_saved
         FROM articles a
         JOIN feeds fe ON fe.id = a.feed_id
         LEFT JOIN folders fo ON fo.id = fe.folder_id
         WHERE a.id = ?1",
        params![id],
        |row| {
            Ok(ArticleFull {
                id: row.get(0)?,
                feed_id: row.get(1)?,
                feed_title: row.get(2)?,
                folder_name: row.get(3)?,
                title: row.get(4)?,
                url: row.get(5)?,
                author: row.get(6)?,
                published_at: row.get(7)?,
                content_html: row.get(8)?,
                summary: row.get(9)?,
                is_read: row.get(10)?,
                is_starred: row.get(11)?,
                is_saved: row.get(12)?,
            })
        },
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

/// Sets the read flag on a batch of articles in one statement.
///
/// Also stamps `read_at`, which is what retention prunes on — marking read sets
/// it to now, marking unread clears it, so un-reading an article genuinely
/// restarts its retention window rather than leaving it due for deletion.
///
/// An empty `ids` is a no-op rather than an error, so callers can hand over a
/// selection without checking it first. Ids that no longer exist are ignored.
pub fn set_read(conn: &Connection, ids: &[i64], read: bool) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!("UPDATE articles SET is_read = ?, read_at = ? WHERE id IN ({placeholders})");
    let read_at = if read {
        Value::from(now())
    } else {
        Value::Null
    };
    let mut args: Vec<Value> = vec![read.into(), read_at];
    args.extend(ids.iter().map(|id| Value::from(*id)));
    conn.execute(&sql, params_from_iter(args))?;
    Ok(())
}

/// Marks every article matching `filter` read. Returns the number changed.
///
/// Only unread rows are touched, so the count is the number of articles that
/// actually flipped and 0 means the filter was already fully read. Note this
/// ignores any search text and the unread-only toggle: it acts on the whole
/// filter, not on whatever subset the list pane happens to be showing.
pub fn mark_filter_read(conn: &Connection, filter: Filter) -> Result<usize> {
    let (clause, arg): (&str, Option<Value>) = match filter {
        Filter::All => ("1 = 1", None),
        Filter::Starred => ("is_starred = 1", None),
        Filter::Saved => ("is_saved = 1", None),
        Filter::Feed { id } => ("feed_id = ?", Some(id.into())),
        Filter::Folder { id } => (
            "feed_id IN (SELECT id FROM feeds WHERE folder_id = ?)",
            Some(id.into()),
        ),
    };
    // Stamps `read_at` for the same reason `set_read` does — retention prunes on
    // it, and a row marked read without one would never be pruned at all.
    let sql =
        format!("UPDATE articles SET is_read = 1, read_at = ? WHERE is_read = 0 AND {clause}");
    let mut args: Vec<Value> = vec![now().into()];
    args.extend(arg);
    let changed = conn.execute(&sql, params_from_iter(args))?;
    Ok(changed)
}

/// Flips `column` for one article and returns the new value.
///
/// The column name is interpolated into the SQL, so this must stay private and
/// only ever be handed a literal.
///
/// # Errors
///
/// [`AppError::NotFound`] if no article has that id.
fn toggle_flag(conn: &Connection, id: i64, column: &str) -> Result<bool> {
    // `column` is never user input — only the two literals below.
    let sql = format!("UPDATE articles SET {column} = NOT {column} WHERE id = ?1");
    let changed = conn.execute(&sql, params![id])?;
    if changed == 0 {
        return Err(AppError::NotFound);
    }
    let sql = format!("SELECT {column} FROM articles WHERE id = ?1");
    Ok(conn.query_row(&sql, params![id], |r| r.get(0))?)
}

/// Stars or unstars an article, returning true if it is now starred.
///
/// Starred articles are exempt from [`prune_articles`], so this is also how the
/// user keeps something indefinitely.
///
/// # Errors
///
/// [`AppError::NotFound`] if no article has that id.
pub fn toggle_star(conn: &Connection, id: i64) -> Result<bool> {
    toggle_flag(conn, id, "is_starred")
}

/// Adds or removes an article from the read-later pile, returning true if it is
/// now saved.
///
/// Saved is independent of starred; either one exempts an article from
/// [`prune_articles`].
///
/// # Errors
///
/// [`AppError::NotFound`] if no article has that id.
pub fn toggle_saved(conn: &Connection, id: i64) -> Result<bool> {
    toggle_flag(conn, id, "is_saved")
}

/// The three counts on the sidebar's pseudo-feeds, in a single round trip.
///
/// Counts span every feed and folder. Starred and saved count all such
/// articles, read or not — unlike `total`, which is unread only.
pub fn unread_summary(conn: &Connection) -> Result<UnreadSummary> {
    Ok(conn.query_row(
        "SELECT
            (SELECT count(*) FROM articles WHERE is_read = 0),
            (SELECT count(*) FROM articles WHERE is_starred = 1),
            (SELECT count(*) FROM articles WHERE is_saved = 1)",
        [],
        |row| {
            Ok(UnreadSummary {
                total: row.get(0)?,
                starred: row.get(1)?,
                saved: row.get(2)?,
            })
        },
    )?)
}

/// Deletes articles read more than `retention_days` ago, returning how many went.
///
/// Without this the database only ever grows. Starred and saved articles are
/// exempt: the user asked to keep those, and that is the whole point of the
/// flags. Unread articles are exempt too — deleting something the user has not
/// seen is the one unforgivable failure for a reader.
///
/// The window is measured from `read_at`, never from `published_at`. Publication
/// date is the wrong clock: subscribing to a feed with a backlog and reading one
/// old post would otherwise delete it at the next launch, moments after reading
/// it, while a feed with a far-future `published_at` would never be pruned at
/// all. A read row with no `read_at` is left alone rather than guessed at —
/// failing to prune is a much smaller sin than deleting something wrongly.
pub fn prune_articles(conn: &Connection, retention_days: i64) -> Result<usize> {
    let cutoff = now() - retention_days * 24 * 3600;
    let deleted = conn.execute(
        "DELETE FROM articles
          WHERE is_read = 1 AND is_starred = 0 AND is_saved = 0
            AND read_at IS NOT NULL AND read_at < ?1",
        params![cutoff],
    )?;
    Ok(deleted)
}

/// An article as produced by the sync pipeline, ready to store.
pub struct IncomingArticle {
    pub guid: String,
    pub title: String,
    pub url: Option<String>,
    pub author: Option<String>,
    pub published_at: Option<i64>,
    /// Already sanitized.
    pub content_html: Option<String>,
    pub summary: Option<String>,
}

/// Inserts a new article, or refreshes an existing one's content in place.
///
/// Returns true when the article is new. Read/starred/saved are never touched
/// on update: an edited post must not resurface as unread or lose its star.
pub fn upsert_article(conn: &Connection, feed_id: i64, article: &IncomingArticle) -> Result<bool> {
    // An upsert reports the same `changes()` for insert and update, so ask
    // first. There is only ever one writer, so this cannot race.
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM articles WHERE feed_id = ?1 AND guid = ?2",
            params![feed_id, article.guid],
            |r| r.get(0),
        )
        .optional()?;

    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE articles SET title = ?2, url = ?3, author = ?4, published_at = ?5,
                        content_html = ?6, summary = ?7
                 WHERE id = ?1",
                params![
                    id,
                    article.title,
                    article.url,
                    article.author,
                    article.published_at,
                    article.content_html,
                    article.summary,
                ],
            )?;
            Ok(false)
        }
        None => {
            conn.execute(
                "INSERT INTO articles
                    (feed_id, guid, title, url, author, published_at, content_html, summary, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    feed_id,
                    article.guid,
                    article.title,
                    article.url,
                    article.author,
                    article.published_at,
                    article.content_html,
                    article.summary,
                    now(),
                ],
            )?;
            Ok(true)
        }
    }
}

/* ---------------- ui state ---------------- */

/// Reads one entry from the small key/value table that remembers UI choices
/// across launches.
///
/// Returns `None` when the key was never written, which callers should read as
/// "use the default" rather than as an error.
pub fn get_ui_state(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM ui_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?)
}

/// Writes one UI-state entry, overwriting any previous value for `key`.
///
/// Values are opaque strings; anything structured is the caller's to encode and
/// to parse defensively on the way back out.
pub fn set_ui_state(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
