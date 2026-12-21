//! Real feed subscriptions installed on first launch.
//!
//! These are subscriptions, not article fixtures: the sync engine fetches the
//! publishers' actual content. A marker is written in the same transaction so
//! defaults are offered exactly once and a feed the user removes stays removed.

use rusqlite::{Connection, params_from_iter};

use crate::db::repo;
use crate::error::Result;

const INSTALLED_KEY: &str = "default_feeds_v1_installed";

struct DefaultFeed {
    title: &'static str,
    feed_url: &'static str,
    site_url: &'static str,
}

const DEFAULT_FEEDS: &[DefaultFeed] = &[
    DefaultFeed {
        title: "Hacker News",
        feed_url: "https://news.ycombinator.com/rss",
        site_url: "https://news.ycombinator.com/",
    },
    DefaultFeed {
        title: "Lobsters",
        feed_url: "https://lobste.rs/rss",
        site_url: "https://lobste.rs/",
    },
    DefaultFeed {
        title: "GitHub Blog",
        feed_url: "https://github.blog/feed/",
        site_url: "https://github.blog/",
    },
    DefaultFeed {
        title: "Rust Blog",
        feed_url: "https://blog.rust-lang.org/feed.xml",
        site_url: "https://blog.rust-lang.org/",
    },
    DefaultFeed {
        title: "Go Blog",
        feed_url: "https://go.dev/blog/feed.atom",
        site_url: "https://go.dev/blog/",
    },
    DefaultFeed {
        title: "Python Blog",
        feed_url: "https://blog.python.org/feeds/posts/default?alt=rss",
        site_url: "https://blog.python.org/",
    },
    DefaultFeed {
        title: "Mozilla Hacks",
        feed_url: "https://hacks.mozilla.org/feed/",
        site_url: "https://hacks.mozilla.org/",
    },
    DefaultFeed {
        title: "Cloudflare Blog",
        feed_url: "https://blog.cloudflare.com/rss/",
        site_url: "https://blog.cloudflare.com/",
    },
];

const LEGACY_DEMO_URLS: &[&str] = &[
    "https://example.com/hacker-news/feed.xml",
    "https://example.com/github-blog/feed.xml",
    "https://example.com/lobsters/feed.xml",
    "https://example.com/css-tricks/feed.xml",
    "https://example.com/smashing-mag/feed.xml",
    "https://example.com/the-verge/feed.xml",
    "https://example.com/ars-technica/feed.xml",
    "https://example.com/stratechery/feed.xml",
];

/// Installs the starter subscriptions once, preserving subscriptions already
/// present. Also removes the old design fixture when its complete, exact set of
/// eight placeholder URLs is found.
pub fn install(conn: &Connection) -> Result<()> {
    if repo::get_ui_state(conn, INSTALLED_KEY)?.is_some() {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    remove_legacy_demo(&tx)?;

    for feed in DEFAULT_FEEDS {
        if repo::find_feed_by_url(&tx, feed.feed_url)?.is_none() {
            repo::insert_feed(&tx, feed.title, feed.feed_url, Some(feed.site_url), None)?;
        }
    }
    repo::set_ui_state(&tx, INSTALLED_KEY, "1")?;
    tx.commit()?;
    Ok(())
}

fn remove_legacy_demo(conn: &Connection) -> Result<()> {
    let placeholders = std::iter::repeat_n("?", LEGACY_DEMO_URLS.len())
        .collect::<Vec<_>>()
        .join(", ");
    let count: i64 = conn.query_row(
        &format!("SELECT count(*) FROM feeds WHERE feed_url IN ({placeholders})"),
        params_from_iter(LEGACY_DEMO_URLS.iter()),
        |row| row.get(0),
    )?;

    // Requiring the entire set makes this cleanup specific to the former app
    // fixture rather than deleting an arbitrary example.com subscription.
    if count == LEGACY_DEMO_URLS.len() as i64 {
        conn.execute(
            &format!("DELETE FROM feeds WHERE feed_url IN ({placeholders})"),
            params_from_iter(LEGACY_DEMO_URLS.iter()),
        )?;
        conn.execute(
            "DELETE FROM folders
             WHERE name IN ('dev', 'design', 'industry')
               AND NOT EXISTS (SELECT 1 FROM feeds WHERE folder_id = folders.id)",
            [],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn installs_eight_real_feeds_once() {
        let db = Db::open_in_memory().unwrap();
        db.with(install).unwrap();
        db.with(install).unwrap();

        let feeds = db.with(repo::list_feeds).unwrap();
        assert_eq!(feeds.len(), DEFAULT_FEEDS.len());
        assert!(
            feeds
                .iter()
                .all(|feed| !feed.feed_url.contains("example.com"))
        );
    }

    #[test]
    fn preserves_existing_feeds_and_does_not_duplicate_a_default() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            repo::insert_feed(conn, "mine", "https://mine.example/feed", None, None)?;
            repo::insert_feed(
                conn,
                "my HN title",
                "https://news.ycombinator.com/rss",
                None,
                None,
            )?;
            install(conn)
        })
        .unwrap();

        let feeds = db.with(repo::list_feeds).unwrap();
        assert_eq!(feeds.len(), DEFAULT_FEEDS.len() + 1);
        assert_eq!(
            feeds
                .iter()
                .filter(|feed| feed.feed_url == "https://news.ycombinator.com/rss")
                .count(),
            1
        );
    }

    #[test]
    fn a_removed_default_does_not_reappear() {
        let db = Db::open_in_memory().unwrap();
        db.with(install).unwrap();
        let removed = db.with(repo::list_feeds).unwrap()[0].id;
        db.with(|conn| repo::remove_feed(conn, removed)).unwrap();
        db.with(install).unwrap();

        assert_eq!(
            db.with(repo::list_feeds).unwrap().len(),
            DEFAULT_FEEDS.len() - 1
        );
    }

    #[test]
    fn replaces_only_the_complete_legacy_demo_set() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            for (index, url) in LEGACY_DEMO_URLS.iter().enumerate() {
                repo::insert_feed(conn, &format!("demo {index}"), url, None, None)?;
            }
            repo::insert_feed(conn, "mine", "https://mine.example/feed", None, None)?;
            install(conn)
        })
        .unwrap();

        let feeds = db.with(repo::list_feeds).unwrap();
        assert_eq!(feeds.len(), DEFAULT_FEEDS.len() + 1);
        assert!(
            feeds
                .iter()
                .any(|feed| feed.feed_url == "https://mine.example/feed")
        );
    }
}
