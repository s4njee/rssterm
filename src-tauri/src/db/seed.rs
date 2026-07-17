//! Development seed: the demo data from the design handoff.
//!
//! Used to build and eyeball the UI without subscribing to real feeds. Enabled
//! with `RSSTERM_SEED=1` (debug builds only — see `lib.rs`).
//!
//! A note on the counts: the handoff's headline "55 unread" does not reconcile
//! with its own per-feed numbers, which add up to 57 (dev 20 + design 4 +
//! industry 33). The per-feed counts are the more specific spec, so the seed
//! reproduces those and the totals fall out of SQL at 57.

use rusqlite::Connection;

use crate::db::repo::{self, IncomingArticle};
use crate::error::Result;

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

const CALM_INTERFACES_BODY: &str = r#"
<p>Every interface makes a demand on the person using it. Some ask for a glance; others ask for everything you have. The difference between the two is rarely the number of features — it is the number of decisions the design quietly makes on your behalf.</p>
<p>A calm interface is not an empty one. It is an interface that knows what you came for and puts that first, then lets the rest recede until you reach for it. Reading is the clearest test of this.</p>
<h2>Attention is a budget, not a well</h2>
<p>Treat every notification, badge, and animated flourish as a withdrawal. Spend where it matters and stay quiet everywhere else. The unread dot earns its place precisely because the rest of the screen refuses to compete with it.</p>
<blockquote><p>"The best reader is the one you forget you are using."</p></blockquote>
<p>This is why restraint reads as quality. When the palette holds to two neutral tones and a single accent, the eye stops hunting for meaning in color and returns to the words.</p>
"#;

/// (feed title, unread target from the handoff)
struct SeedFeed {
    title: &'static str,
    folder: &'static str,
    unread: usize,
}

const FEEDS: &[SeedFeed] = &[
    SeedFeed {
        title: "hacker news",
        folder: "dev",
        unread: 12,
    },
    SeedFeed {
        title: "github blog",
        folder: "dev",
        unread: 3,
    },
    SeedFeed {
        title: "lobsters",
        folder: "dev",
        unread: 5,
    },
    SeedFeed {
        title: "css-tricks",
        folder: "design",
        unread: 2,
    },
    SeedFeed {
        title: "smashing mag",
        folder: "design",
        unread: 2,
    },
    SeedFeed {
        title: "the verge",
        folder: "industry",
        unread: 24,
    },
    SeedFeed {
        title: "ars technica",
        folder: "industry",
        unread: 8,
    },
    SeedFeed {
        title: "stratechery",
        folder: "industry",
        unread: 1,
    },
];

/// The nine articles the handoff shows in the list, in order.
/// (feed, title, age in seconds, is_read, is_starred)
const HEADLINE: &[(&str, &str, i64, bool, bool)] = &[
    (
        "hacker news",
        "Show HN: a local-first sync engine written in Rust",
        18 * 60,
        false,
        false,
    ),
    (
        "hacker news",
        "The hidden cost of microservices at scale",
        41 * 60,
        false,
        false,
    ),
    (
        "smashing mag",
        "Designing calm interfaces — and why attention is the real currency",
        2 * HOUR,
        false,
        true,
    ),
    (
        "css-tricks",
        "Container queries are finally everywhere",
        3 * HOUR,
        false,
        false,
    ),
    (
        "the verge",
        "Apple's new chip pushes on-device AI further",
        4 * HOUR,
        false,
        false,
    ),
    (
        "github blog",
        "Introducing repository rulesets for everyone",
        5 * HOUR,
        true,
        false,
    ),
    (
        "ars technica",
        "Inside the race to standardize passkeys",
        6 * HOUR,
        true,
        false,
    ),
    (
        "lobsters",
        "SQLite as an application file format, revisited",
        8 * HOUR,
        true,
        false,
    ),
    (
        "stratechery",
        "The platform shift nobody is pricing in",
        DAY,
        true,
        false,
    ),
];

/// True when the database has never been seeded or used.
pub fn is_empty(conn: &Connection) -> Result<bool> {
    let feeds: i64 = conn.query_row("SELECT count(*) FROM feeds", [], |r| r.get(0))?;
    Ok(feeds == 0)
}

/// Populates the handoff's demo data. No-op if any feed already exists.
pub fn seed(conn: &Connection) -> Result<()> {
    if !is_empty(conn)? {
        return Ok(());
    }

    let now = repo::now();

    for name in ["dev", "design", "industry"] {
        repo::create_folder(conn, name)?;
    }

    for feed in FEEDS {
        let folder_id = repo::find_folder_by_name(conn, feed.folder)?;
        let slug = feed.title.replace(' ', "-");
        let feed_id = repo::insert_feed(
            conn,
            feed.title,
            &format!("https://example.com/{slug}/feed.xml"),
            Some(&format!("https://example.com/{slug}")),
            folder_id,
        )?;

        // The nine articles from the design, so the top of the list matches it.
        let headline: Vec<_> = HEADLINE.iter().filter(|h| h.0 == feed.title).collect();
        for (index, (_, title, age, is_read, is_starred)) in headline.iter().enumerate() {
            let body = if title.starts_with("Designing calm") {
                CALM_INTERFACES_BODY.to_string()
            } else {
                format!("<p>{title}.</p><p>Placeholder body for the design seed.</p>")
            };
            repo::upsert_article(
                conn,
                feed_id,
                &IncomingArticle {
                    guid: format!("seed-{slug}-headline-{index}"),
                    title: title.to_string(),
                    url: Some(format!("https://example.com/{slug}/{index}")),
                    author: Some(if title.starts_with("Designing calm") {
                        "maya_ellison".into()
                    } else {
                        "staff".to_string()
                    }),
                    published_at: Some(now - age),
                    content_html: Some(body),
                    summary: None,
                },
            )?;
            if *is_read {
                let id = last_article_id(conn)?;
                repo::set_read(conn, &[id], true)?;
            }
            if *is_starred {
                let id = last_article_id(conn)?;
                repo::toggle_star(conn, id)?;
            }
        }

        // Mark the feed synced. Its example.com URL will never resolve, so
        // without this every launch would fire a doomed refresh and paint the
        // sidebar with error glyphs the design does not have.
        repo::mark_feed_synced(conn, feed_id, None, None)?;

        // Filler to reach the handoff's per-feed unread count. Always older
        // than the headline articles so the top of the list still matches.
        let unread_headlines = headline.iter().filter(|h| !h.3).count();
        let filler = feed.unread.saturating_sub(unread_headlines);
        for n in 0..filler {
            repo::upsert_article(
                conn,
                feed_id,
                &IncomingArticle {
                    guid: format!("seed-{slug}-filler-{n}"),
                    title: format!("{} — earlier story #{}", feed.title, n + 1),
                    url: Some(format!("https://example.com/{slug}/filler/{n}")),
                    author: Some("staff".into()),
                    published_at: Some(now - 2 * DAY - (n as i64) * HOUR),
                    content_html: Some("<p>Placeholder body for the design seed.</p>".into()),
                    summary: None,
                },
            )?;
        }
    }

    // The handoff shows 8 starred and 3 saved. One article (calm interfaces) is
    // already starred, so top up from the oldest articles, which keeps the
    // visible top of the list identical to the design.
    top_up_flag(conn, "is_starred", 8)?;
    top_up_flag(conn, "is_saved", 3)?;

    Ok(())
}

fn last_article_id(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT max(id) FROM articles", [], |r| r.get(0))?)
}

/// Sets `column` on the oldest articles until `target` of them have it.
fn top_up_flag(conn: &Connection, column: &str, target: i64) -> Result<()> {
    // `column` is a literal from the caller, never user input.
    let current: i64 = conn.query_row(
        &format!("SELECT count(*) FROM articles WHERE {column} = 1"),
        [],
        |r| r.get(0),
    )?;
    let needed = target - current;
    if needed <= 0 {
        return Ok(());
    }
    conn.execute(
        &format!(
            "UPDATE articles SET {column} = 1 WHERE id IN
             (SELECT id FROM articles WHERE {column} = 0
              ORDER BY published_at ASC LIMIT ?1)"
        ),
        [needed],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::models::Filter;

    #[test]
    fn seed_reproduces_the_handoff_counts() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            seed(conn)?;

            let feeds = repo::list_feeds(conn)?;
            for expected in FEEDS {
                let feed = feeds.iter().find(|f| f.title == expected.title).unwrap();
                assert_eq!(
                    feed.unread_count, expected.unread as i64,
                    "{} unread count",
                    expected.title
                );
            }

            let folders = repo::list_folders(conn)?;
            for (name, unread) in [("dev", 20), ("design", 4), ("industry", 33)] {
                let folder = folders.iter().find(|f| f.name == name).unwrap();
                assert_eq!(folder.unread_count, unread, "{name} folder unread count");
            }

            let summary = repo::unread_summary(conn)?;
            assert_eq!(
                summary.total, 57,
                "per-feed counts sum to 57, not the mock's 55"
            );
            assert_eq!(summary.starred, 8);
            assert_eq!(summary.saved, 3);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn seed_puts_the_handoff_articles_at_the_top_of_the_list() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            seed(conn)?;
            let list = repo::list_articles(
                conn,
                repo::ListQuery {
                    filter: Filter::All,
                    search: None,
                    unread_only: false,
                    keep_id: None,
                },
                9,
                0,
            )?;
            let titles: Vec<_> = list.iter().map(|a| a.title.as_str()).collect();
            let expected: Vec<_> = HEADLINE.iter().map(|h| h.1).collect();
            assert_eq!(titles, expected);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn seed_is_a_no_op_when_feeds_exist() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            seed(conn)?;
            seed(conn)?;
            let feeds = repo::list_feeds(conn)?;
            assert_eq!(feeds.len(), FEEDS.len());
            Ok(())
        })
        .unwrap();
    }
}
