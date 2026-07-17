//! Every SQL statement in the app lives here. Callers pass a `&Connection`
//! (see [`crate::db::Db::with`]) and get domain types back.

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};

use crate::error::{AppError, Result};
use crate::models::{ArticleFull, ArticleListItem, Feed, Filter, Folder, UnreadSummary};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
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

pub fn find_folder_by_name(conn: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM folders WHERE name = ?1 COLLATE NOCASE",
            params![name.trim()],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn set_folder_collapsed(conn: &Connection, id: i64, collapsed: bool) -> Result<()> {
    conn.execute(
        "UPDATE folders SET collapsed = ?2 WHERE id = ?1",
        params![id, collapsed],
    )?;
    Ok(())
}

pub fn rename_folder(conn: &Connection, id: i64, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::Other("folder name cannot be empty".into()));
    }
    conn.execute(
        "UPDATE folders SET name = ?2 WHERE id = ?1",
        params![id, name],
    )?;
    Ok(())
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

pub fn list_feeds(conn: &Connection) -> Result<Vec<Feed>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {FEED_COLUMNS} FROM feeds fe ORDER BY fe.sort_order, fe.title"
    ))?;
    let rows = stmt.query_map([], map_feed)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn get_feed(conn: &Connection, id: i64) -> Result<Feed> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {FEED_COLUMNS} FROM feeds fe WHERE fe.id = ?1"
    ))?;
    stmt.query_row(params![id], map_feed)
        .optional()?
        .ok_or(AppError::NotFound)
}

pub fn find_feed_by_url(conn: &Connection, feed_url: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM feeds WHERE feed_url = ?1",
            params![feed_url],
            |r| r.get(0),
        )
        .optional()?)
}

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

pub fn remove_feed(conn: &Connection, id: i64) -> Result<()> {
    // Articles go with it via ON DELETE CASCADE.
    conn.execute("DELETE FROM feeds WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn rename_feed(conn: &Connection, id: i64, title: &str) -> Result<()> {
    let title = title.trim();
    if title.is_empty() {
        return Err(AppError::Other("feed title cannot be empty".into()));
    }
    conn.execute(
        "UPDATE feeds SET title = ?2 WHERE id = ?1",
        params![id, title],
    )?;
    Ok(())
}

pub fn move_feed(conn: &Connection, id: i64, folder_id: Option<i64>) -> Result<()> {
    conn.execute(
        "UPDATE feeds SET folder_id = ?2 WHERE id = ?1",
        params![id, folder_id],
    )?;
    Ok(())
}

/// Conditional-GET validators, read before each fetch.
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

pub fn set_read(conn: &Connection, ids: &[i64], read: bool) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!("UPDATE articles SET is_read = ? WHERE id IN ({placeholders})");
    let mut args: Vec<Value> = vec![read.into()];
    args.extend(ids.iter().map(|id| Value::from(*id)));
    conn.execute(&sql, params_from_iter(args))?;
    Ok(())
}

/// Marks every article matching `filter` read. Returns the number changed.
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
    let sql = format!("UPDATE articles SET is_read = 1 WHERE is_read = 0 AND {clause}");
    let changed = match arg {
        Some(value) => conn.execute(&sql, params_from_iter(std::iter::once(value)))?,
        None => conn.execute(&sql, [])?,
    };
    Ok(changed)
}

/// Flips `column` for one article and returns the new value.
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

pub fn toggle_star(conn: &Connection, id: i64) -> Result<bool> {
    toggle_flag(conn, id, "is_starred")
}

pub fn toggle_saved(conn: &Connection, id: i64) -> Result<bool> {
    toggle_flag(conn, id, "is_saved")
}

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

/// Deletes read articles older than `retention_days`, returning how many went.
///
/// Without this the database only ever grows. Starred and saved articles are
/// exempt: the user asked to keep those, and that is the whole point of the
/// flags. Unread articles are exempt too — deleting something the user has not
/// seen is the one unforgivable failure for a reader.
pub fn prune_articles(conn: &Connection, retention_days: i64) -> Result<usize> {
    let cutoff = now() - retention_days * 24 * 3600;
    let deleted = conn.execute(
        "DELETE FROM articles
          WHERE is_read = 1 AND is_starred = 0 AND is_saved = 0
            AND coalesce(published_at, created_at) < ?1",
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

pub fn get_ui_state(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM ui_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn set_ui_state(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
