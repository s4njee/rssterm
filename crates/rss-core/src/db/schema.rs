//! Schema migrations.
//!
//! Migrations are applied in order and tracked with SQLite's `user_version`
//! pragma. To change the schema, append a new entry to `MIGRATIONS` — never
//! edit an existing one, since shipped databases have already applied it.

use rusqlite::Connection;

use crate::error::Result;

const MIGRATIONS: &[&str] = &[
    // v1 — initial schema
    r#"
    CREATE TABLE folders (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL UNIQUE,
        collapsed  INTEGER NOT NULL DEFAULT 0,
        sort_order INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE feeds (
        id             INTEGER PRIMARY KEY,
        folder_id      INTEGER REFERENCES folders(id) ON DELETE SET NULL,
        title          TEXT NOT NULL,
        feed_url       TEXT NOT NULL UNIQUE,
        site_url       TEXT,
        etag           TEXT,
        last_modified  TEXT,
        last_synced_at INTEGER,
        last_error     TEXT,
        sort_order     INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE articles (
        id           INTEGER PRIMARY KEY,
        feed_id      INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
        guid         TEXT NOT NULL,
        title        TEXT NOT NULL,
        url          TEXT,
        author       TEXT,
        published_at INTEGER,
        content_html TEXT,
        summary      TEXT,
        is_read      INTEGER NOT NULL DEFAULT 0,
        is_starred   INTEGER NOT NULL DEFAULT 0,
        is_saved     INTEGER NOT NULL DEFAULT 0,
        created_at   INTEGER NOT NULL,
        UNIQUE (feed_id, guid)
    );

    CREATE INDEX idx_articles_feed_unread ON articles (feed_id, is_read);
    CREATE INDEX idx_articles_published ON articles (published_at DESC);
    CREATE INDEX idx_articles_starred ON articles (is_starred) WHERE is_starred = 1;
    CREATE INDEX idx_articles_saved ON articles (is_saved) WHERE is_saved = 1;

    -- Small key/value bag for UI state that should survive a restart
    -- (active filter, selected article, window geometry).
    CREATE TABLE ui_state (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    "#,
    // v2 — sync backoff for feeds that keep failing.
    //
    // `last_synced_at` deliberately only advances on success, so it cannot double
    // as "when did we last try". Backoff needs the attempt time.
    r#"
    ALTER TABLE feeds ADD COLUMN consecutive_failures INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE feeds ADD COLUMN last_attempt_at INTEGER;
    "#,
    // v3 — when an article was read, so retention can key off that.
    //
    // Retention previously keyed off `published_at`, which deletes by the wrong
    // clock entirely: an article published two years ago but fetched and read
    // today was eligible for deletion at the very next launch, while a feed
    // shipping a far-future `published_at` was never pruned at all.
    //
    // Backfilling with `created_at` is the honest answer for rows that predate
    // this column: we cannot know when they were read, but we know we could not
    // have read them before we fetched them. It is also always later than
    // `published_at`, so nothing becomes eligible sooner than it already was.
    r#"
    ALTER TABLE articles ADD COLUMN read_at INTEGER;
    UPDATE articles SET read_at = created_at WHERE is_read = 1;
    "#,
    // v4 — full-text fetching is opt-in and never overwrites the feed's body.
    r#"
    ALTER TABLE feeds ADD COLUMN fetch_full_content INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE articles ADD COLUMN extracted_html TEXT;
    ALTER TABLE articles ADD COLUMN extraction_attempted_at INTEGER;
    "#,
];

/// Bring `conn` up to the latest schema version. Safe to call on every launch.
pub fn migrate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let current = version as usize;

    for (index, migration) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(migration)?;
        // `user_version` does not accept a bind parameter.
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_from_empty() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);

        // Tables exist and are queryable.
        for table in ["folders", "feeds", "articles", "ui_state"] {
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_or_else(|e| panic!("table {table} missing: {e}"));
        }
    }

    #[test]
    fn migrate_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
    }
}
