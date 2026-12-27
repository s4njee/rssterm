//! Repository tests. Each builds a small in-memory database rather than using
//! the design seed, so the expectations stay readable.

use super::repo::{self, IncomingArticle, ListQuery};
use crate::db::Db;
use crate::models::Filter;

/// Two folders, three feeds, and articles with known flags:
///
/// | feed        | folder | article        | read | star | save |
/// |-------------|--------|----------------|------|------|------|
/// | hacker news | dev    | rust sync      | no   | yes  | no   |
/// | hacker news | dev    | microservices  | yes  | no   | yes  |
/// | css-tricks  | design | container      | no   | no   | no   |
/// | orphan      | (none) | loose story    | no   | no   | no   |
fn fixture() -> Db {
    let db = Db::open_in_memory().unwrap();
    db.with(|conn| {
        let dev = repo::create_folder(conn, "dev")?;
        let design = repo::create_folder(conn, "design")?;

        let hn = repo::insert_feed(
            conn,
            "hacker news",
            "https://hn.example/feed",
            None,
            Some(dev),
        )?;
        let css = repo::insert_feed(
            conn,
            "css-tricks",
            "https://css.example/feed",
            None,
            Some(design),
        )?;
        let orphan = repo::insert_feed(conn, "orphan", "https://orphan.example/feed", None, None)?;

        let add =
            |feed_id: i64, guid: &str, title: &str, published: i64| -> crate::error::Result<i64> {
                repo::upsert_article(
                    conn,
                    feed_id,
                    &IncomingArticle {
                        guid: guid.into(),
                        title: title.into(),
                        url: Some(format!("https://example.com/{guid}")),
                        author: Some("author".into()),
                        published_at: Some(published),
                        content_html: Some(format!("<p>{title}</p>")),
                        summary: None,
                    },
                )?;
                Ok(conn.query_row("SELECT max(id) FROM articles", [], |r| r.get(0))?)
            };

        let rust = add(
            hn,
            "rust-sync",
            "a local-first sync engine written in Rust",
            300,
        )?;
        let micro = add(
            hn,
            "micro",
            "The hidden cost of microservices at scale",
            200,
        )?;
        add(
            css,
            "container",
            "Container queries are finally everywhere",
            100,
        )?;
        add(orphan, "loose", "A story with no folder", 50)?;

        repo::toggle_star(conn, rust)?;
        repo::set_read(conn, &[micro], true)?;
        repo::toggle_saved(conn, micro)?;
        Ok(())
    })
    .unwrap();
    db
}

/// The common case: showing read and unread alike.
fn query(filter: Filter, search: Option<&str>) -> ListQuery<'_> {
    ListQuery {
        filter,
        search,
        unread_only: false,
        keep_id: None,
    }
}

fn titles(db: &Db, filter: Filter, search: Option<&str>) -> Vec<String> {
    db.with(|conn| repo::list_articles(conn, query(filter, search), 100, 0))
        .unwrap()
        .into_iter()
        .map(|a| a.title)
        .collect()
}

#[test]
fn filter_all_returns_every_article_newest_first() {
    let db = fixture();
    assert_eq!(
        titles(&db, Filter::All, None),
        [
            "a local-first sync engine written in Rust",
            "The hidden cost of microservices at scale",
            "Container queries are finally everywhere",
            "A story with no folder",
        ]
    );
}

#[test]
fn filter_starred_and_saved_are_independent() {
    let db = fixture();
    assert_eq!(
        titles(&db, Filter::Starred, None),
        ["a local-first sync engine written in Rust"]
    );
    assert_eq!(
        titles(&db, Filter::Saved, None),
        ["The hidden cost of microservices at scale"]
    );
}

#[test]
fn filter_by_feed_and_by_folder() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();
    let folders = db.with(repo::list_folders).unwrap();
    let dev = folders.iter().find(|f| f.name == "dev").unwrap();

    assert_eq!(titles(&db, Filter::Feed { id: hn.id }, None).len(), 2);
    assert_eq!(titles(&db, Filter::Folder { id: dev.id }, None).len(), 2);
}

#[test]
fn search_matches_article_title_and_feed_name() {
    let db = fixture();
    // by article title
    assert_eq!(titles(&db, Filter::All, Some("microservices")).len(), 1);
    // by feed name — "hacker news" has two articles
    assert_eq!(titles(&db, Filter::All, Some("hacker")).len(), 2);
    // case-insensitive (SQLite LIKE is ASCII-case-insensitive by default)
    assert_eq!(titles(&db, Filter::All, Some("RUST")).len(), 1);
    // blank search is ignored rather than matching nothing
    assert_eq!(titles(&db, Filter::All, Some("   ")).len(), 4);
}

#[test]
fn search_composes_with_the_active_filter() {
    let db = fixture();
    // "rust" matches a starred article; "microservices" does not.
    assert_eq!(titles(&db, Filter::Starred, Some("rust")).len(), 1);
    assert_eq!(titles(&db, Filter::Starred, Some("microservices")).len(), 0);
}

#[test]
fn search_treats_like_wildcards_as_literal_text() {
    let db = fixture();
    // Without escaping, "%" would match every row.
    assert_eq!(titles(&db, Filter::All, Some("%")).len(), 0);
    assert_eq!(titles(&db, Filter::All, Some("_")).len(), 0);
}

#[test]
fn unread_counts_are_aggregated_per_feed_and_folder() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();
    // one of hacker news' two articles is read
    assert_eq!(hn.unread_count, 1);

    let folders = db.with(repo::list_folders).unwrap();
    let dev = folders.iter().find(|f| f.name == "dev").unwrap();
    assert_eq!(dev.unread_count, 1);

    let summary = db.with(repo::unread_summary).unwrap();
    assert_eq!(summary.total, 3);
    assert_eq!(summary.starred, 1);
    assert_eq!(summary.saved, 1);
}

#[test]
fn toggling_returns_the_new_value_and_round_trips() {
    let db = fixture();
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("container")), 1, 0)?[0].id)
        })
        .unwrap();

    db.with(|conn| {
        assert!(repo::toggle_star(conn, id)?);
        assert!(!repo::toggle_star(conn, id)?);
        assert!(repo::toggle_saved(conn, id)?);
        assert!(!repo::toggle_saved(conn, id)?);
        Ok(())
    })
    .unwrap();
}

#[test]
fn toggling_a_missing_article_is_an_error_not_a_silent_success() {
    let db = fixture();
    let result = db.with(|conn| repo::toggle_star(conn, 9999));
    assert!(matches!(result, Err(crate::error::AppError::NotFound)));
}

#[test]
fn mark_filter_read_only_touches_matching_unread_articles() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();

    let changed = db
        .with(|conn| repo::mark_filter_read(conn, Filter::Feed { id: hn.id }))
        .unwrap();
    // Only the one unread hacker news article; the already-read one is skipped.
    assert_eq!(changed, 1);

    let summary = db.with(repo::unread_summary).unwrap();
    assert_eq!(summary.total, 2, "css-tricks and orphan stay unread");
}

#[test]
fn get_article_includes_feed_and_folder_context() {
    let db = fixture();
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("container")), 1, 0)?[0].id)
        })
        .unwrap();
    let article = db.with(|conn| repo::get_article(conn, id)).unwrap();

    assert_eq!(article.feed_title, "css-tricks");
    assert_eq!(article.folder_name.as_deref(), Some("design"));
    assert_eq!(
        article.content_html.as_deref(),
        Some("<p>Container queries are finally everywhere</p>")
    );
}

#[test]
fn get_article_works_for_a_feed_with_no_folder() {
    let db = fixture();
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("no folder")), 1, 0)?[0].id)
        })
        .unwrap();
    let article = db.with(|conn| repo::get_article(conn, id)).unwrap();
    assert_eq!(article.folder_name, None);
}

#[test]
fn get_missing_article_is_not_found() {
    let db = fixture();
    assert!(matches!(
        db.with(|conn| repo::get_article(conn, 4242)),
        Err(crate::error::AppError::NotFound)
    ));
}

#[test]
fn upsert_reports_insert_once_then_update_and_never_duplicates() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();

    let incoming = IncomingArticle {
        guid: "fresh".into(),
        title: "First title".into(),
        url: None,
        author: None,
        published_at: Some(400),
        content_html: Some("<p>v1</p>".into()),
        summary: None,
    };

    db.with(|conn| {
        assert!(
            repo::upsert_article(conn, hn.id, &incoming)?,
            "first is an insert"
        );
        assert!(
            !repo::upsert_article(conn, hn.id, &incoming)?,
            "second is an update"
        );
        Ok(())
    })
    .unwrap();

    assert_eq!(
        titles(&db, Filter::Feed { id: hn.id }, Some("First title")).len(),
        1
    );
}

#[test]
fn upsert_refreshes_content_without_resetting_read_or_starred_state() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();

    // "micro" is already read and saved; star it too, then re-sync an edited
    // version of the same entry.
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("microservices")), 1, 0)?[0].id)
        })
        .unwrap();
    db.with(|conn| repo::toggle_star(conn, id)).unwrap();

    db.with(|conn| {
        repo::upsert_article(
            conn,
            hn.id,
            &IncomingArticle {
                guid: "micro".into(),
                title: "The hidden cost of microservices at scale (updated)".into(),
                url: None,
                author: None,
                published_at: Some(200),
                content_html: Some("<p>rewritten</p>".into()),
                summary: None,
            },
        )?;
        Ok(())
    })
    .unwrap();

    let article = db.with(|conn| repo::get_article(conn, id)).unwrap();
    assert_eq!(
        article.title,
        "The hidden cost of microservices at scale (updated)"
    );
    assert_eq!(article.content_html.as_deref(), Some("<p>rewritten</p>"));
    assert!(
        article.is_read,
        "an edited article must not resurface as unread"
    );
    assert!(article.is_starred, "an edit must not drop the star");
    assert!(article.is_saved, "an edit must not drop the save");
}

#[test]
fn pagination_pages_without_gaps_or_repeats() {
    let db = fixture();
    let page = |limit, offset| {
        db.with(|conn| repo::list_articles(conn, query(Filter::All, None), limit, offset))
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect::<Vec<_>>()
    };
    let all = page(100, 0);
    let first = page(2, 0);
    let second = page(2, 2);
    assert_eq!([first, second].concat(), all);
}

#[test]
fn removing_a_feed_takes_its_articles_with_it() {
    let db = fixture();
    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();

    db.with(|conn| repo::remove_feed(conn, hn.id)).unwrap();

    assert_eq!(titles(&db, Filter::All, None).len(), 2);
    let summary = db.with(repo::unread_summary).unwrap();
    assert_eq!(summary.total, 2);
}

#[test]
fn deleting_a_folder_keeps_its_feeds_as_uncategorized() {
    let db = fixture();
    let folders = db.with(repo::list_folders).unwrap();
    let dev = folders.iter().find(|f| f.name == "dev").unwrap();

    db.with(|conn| repo::delete_folder(conn, dev.id)).unwrap();

    let feeds = db.with(repo::list_feeds).unwrap();
    let hn = feeds.iter().find(|f| f.title == "hacker news").unwrap();
    assert_eq!(hn.folder_id, None, "feed survives, just uncategorized");
    assert_eq!(titles(&db, Filter::All, None).len(), 4, "articles survive");
}

#[test]
fn subscribing_twice_to_the_same_url_is_rejected() {
    let db = fixture();
    let result =
        db.with(|conn| repo::insert_feed(conn, "dupe", "https://hn.example/feed", None, None));
    assert!(matches!(
        result,
        Err(crate::error::AppError::DuplicateFeed(_))
    ));
}

#[test]
fn creating_a_folder_that_exists_returns_the_existing_one() {
    let db = fixture();
    let (first, second) = db
        .with(|conn| {
            Ok((
                repo::create_folder(conn, "dev")?,
                repo::create_folder(conn, "DEV")?,
            ))
        })
        .unwrap();
    assert_eq!(first, second, "folder names are matched case-insensitively");
}

#[test]
fn unread_only_hides_read_articles_and_composes_with_everything() {
    let db = fixture();
    let unread = |filter, search| {
        db.with(|conn| {
            repo::list_articles(
                conn,
                ListQuery {
                    filter,
                    search,
                    unread_only: true,
                    keep_id: None,
                },
                100,
                0,
            )
        })
        .unwrap()
        .into_iter()
        .map(|a| a.title)
        .collect::<Vec<_>>()
    };

    // "micro" is the only read article in the fixture.
    assert_eq!(unread(Filter::All, None).len(), 3);
    assert!(
        !unread(Filter::All, None)
            .iter()
            .any(|t| t.contains("microservices"))
    );

    // Composes with search...
    assert_eq!(unread(Filter::All, Some("microservices")).len(), 0);
    assert_eq!(unread(Filter::All, Some("rust")).len(), 1);

    // ...and with a filter. The saved article is read, so unread-only empties it.
    assert_eq!(unread(Filter::Saved, None).len(), 0);
    assert_eq!(unread(Filter::Starred, None).len(), 1);
}

#[test]
fn unread_only_still_shows_the_article_being_read() {
    let db = fixture();
    // "micro" is read, so unread-only hides it...
    let micro = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("microservices")), 1, 0)?[0].id)
        })
        .unwrap();

    let with_keep = |keep_id| {
        db.with(|conn| {
            repo::list_articles(
                conn,
                ListQuery {
                    filter: Filter::All,
                    search: None,
                    unread_only: true,
                    keep_id,
                },
                100,
                0,
            )
        })
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect::<Vec<_>>()
    };

    assert!(
        !with_keep(None).contains(&micro),
        "read articles are hidden"
    );
    // ...unless it is the one open in the reader, which must not vanish.
    assert!(with_keep(Some(micro)).contains(&micro));

    // Keeping one article must not drag in any other read article.
    assert_eq!(with_keep(Some(micro)).len(), with_keep(None).len() + 1);
}

#[test]
fn count_matches_the_rows_the_same_query_returns() {
    let db = fixture();
    // The status bar's N is only useful if it agrees with the list, including
    // when the list is paged down to a single row.
    for (filter, search, unread_only) in [
        (Filter::All, None, false),
        (Filter::All, None, true),
        (Filter::All, Some("hacker"), false),
        (Filter::Starred, None, false),
        (Filter::Saved, None, true),
    ] {
        let q = ListQuery {
            filter,
            search,
            unread_only,
            keep_id: None,
        };
        let rows = db
            .with(|conn| repo::list_articles(conn, q, 100, 0))
            .unwrap();
        let count = db.with(|conn| repo::count_articles(conn, q)).unwrap();
        assert_eq!(
            count,
            rows.len() as i64,
            "{filter:?} search={search:?} unread={unread_only}"
        );

        // A count must not shrink just because the page did.
        let one = db.with(|conn| repo::list_articles(conn, q, 1, 0)).unwrap();
        if !rows.is_empty() {
            assert_eq!(one.len(), 1);
            assert_eq!(
                db.with(|conn| repo::count_articles(conn, q)).unwrap(),
                count
            );
        }
    }
}

#[test]
fn prune_deletes_only_old_read_articles() {
    let db = fixture();
    let day = 24 * 3600;

    /// Backdates when an article was read, since prune measures from there.
    fn read_long_ago(db: &Db, id: i64, days: i64) {
        db.with(|conn| repo::set_read(conn, &[id], true)).unwrap();
        db.with(|conn| {
            conn.execute(
                "UPDATE articles SET read_at = ?2 WHERE id = ?1",
                rusqlite::params![id, repo::now() - days * 24 * 3600],
            )?;
            Ok(())
        })
        .unwrap();
    }

    // Fixture flags: rust-sync unread+starred, micro read+saved,
    // container unread, loose unread.
    db.with(|conn| {
        conn.execute(
            "UPDATE articles SET published_at = ?1",
            [repo::now() - 100 * day],
        )?;
        Ok(())
    })
    .unwrap();
    let pruned = db.with(|conn| repo::prune_articles(conn, 90)).unwrap();
    assert_eq!(pruned, 0, "read+saved is exempt, and the rest are unread");

    // Read long ago but starred: still exempt, because it is starred.
    let starred = db
        .with(|conn| Ok(repo::list_articles(conn, query(Filter::Starred, None), 1, 0)?[0].id))
        .unwrap();
    read_long_ago(&db, starred, 100);
    assert_eq!(db.with(|conn| repo::prune_articles(conn, 90)).unwrap(), 0);

    // A plain article read long ago is the only thing prune may take.
    let plain = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("container")), 1, 0)?[0].id)
        })
        .unwrap();
    read_long_ago(&db, plain, 100);
    assert_eq!(
        db.with(|conn| repo::count_prunable_articles(conn, 90))
            .unwrap(),
        1
    );
    assert_eq!(db.with(|conn| repo::prune_articles(conn, 90)).unwrap(), 1);
    assert_eq!(
        db.with(|conn| repo::count_prunable_articles(conn, 90))
            .unwrap(),
        0
    );
    assert!(
        !titles(&db, Filter::All, None)
            .iter()
            .any(|t| t.contains("Container"))
    );
}

#[test]
fn prune_keeps_articles_inside_the_retention_window() {
    let db = fixture();
    let ids: Vec<i64> = db
        .with(|conn| repo::list_articles(conn, query(Filter::All, None), 100, 0))
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect();

    // Read just now, and unflagged.
    db.with(|conn| {
        conn.execute("UPDATE articles SET is_starred = 0, is_saved = 0", [])?;
        repo::set_read(conn, &ids, true)
    })
    .unwrap();

    assert_eq!(db.with(|conn| repo::prune_articles(conn, 90)).unwrap(), 0);
    assert_eq!(titles(&db, Filter::All, None).len(), 4);
}

#[test]
fn prune_measures_from_when_an_article_was_read_not_when_it_was_published() {
    // The bug this guards against: subscribe to a feed with a backlog, read one
    // post published two years ago, and it was deleted at the very next launch
    // — moments after being read, because retention keyed off publication.
    let db = fixture();
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("container")), 1, 0)?[0].id)
        })
        .unwrap();

    db.with(|conn| {
        conn.execute(
            "UPDATE articles SET published_at = ?2 WHERE id = ?1",
            rusqlite::params![id, repo::now() - 730 * 24 * 3600],
        )?;
        // Read right now.
        repo::set_read(conn, &[id], true)
    })
    .unwrap();

    assert_eq!(
        db.with(|conn| repo::prune_articles(conn, 90)).unwrap(),
        0,
        "an ancient article read today must survive"
    );
}

#[test]
fn un_reading_an_article_restarts_its_retention_window() {
    let db = fixture();
    let id = db
        .with(|conn| {
            Ok(repo::list_articles(conn, query(Filter::All, Some("container")), 1, 0)?[0].id)
        })
        .unwrap();

    // Read long ago, so it is due for deletion...
    db.with(|conn| {
        repo::set_read(conn, &[id], true)?;
        conn.execute(
            "UPDATE articles SET read_at = ?2 WHERE id = ?1",
            rusqlite::params![id, repo::now() - 100 * 24 * 3600],
        )?;
        Ok(())
    })
    .unwrap();

    // ...until the user marks it unread again, which clears the stamp.
    db.with(|conn| repo::set_read(conn, &[id], false)).unwrap();
    assert_eq!(db.with(|conn| repo::prune_articles(conn, 90)).unwrap(), 0);

    // Reading it again starts the window from now, not from the old stamp.
    db.with(|conn| repo::set_read(conn, &[id], true)).unwrap();
    assert_eq!(db.with(|conn| repo::prune_articles(conn, 90)).unwrap(), 0);
}

#[test]
fn mark_filter_read_stamps_read_at_so_those_articles_can_be_pruned() {
    // A row marked read without a stamp would never be pruned at all, which is
    // how a "bounded storage" guarantee quietly stops holding.
    let db = fixture();
    db.with(|conn| repo::mark_filter_read(conn, Filter::All))
        .unwrap();

    let unstamped: i64 = db
        .with(|conn| {
            Ok(conn.query_row(
                "SELECT count(*) FROM articles WHERE is_read = 1 AND read_at IS NULL",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(unstamped, 0);
}

#[test]
fn a_failing_feed_accrues_failures_and_a_success_clears_them() {
    let db = fixture();
    let id = db.with(repo::list_feeds).unwrap()[0].id;

    db.with(|conn| repo::mark_feed_error(conn, id, "boom"))
        .unwrap();
    db.with(|conn| repo::mark_feed_error(conn, id, "boom again"))
        .unwrap();

    let candidate = |db: &Db| {
        db.with(repo::feed_sync_candidates)
            .unwrap()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
    };
    let after_failures = candidate(&db);
    assert_eq!(after_failures.consecutive_failures, 2);
    assert!(
        after_failures.last_attempt_at.is_some(),
        "backoff is measured from the attempt"
    );

    // The feed's content is no fresher for having failed.
    let feed = db.with(|conn| repo::get_feed(conn, id)).unwrap();
    assert_eq!(feed.last_synced_at, None);
    assert_eq!(feed.last_error.as_deref(), Some("boom again"));

    db.with(|conn| repo::mark_feed_synced(conn, id, None, None))
        .unwrap();
    assert_eq!(
        candidate(&db).consecutive_failures,
        0,
        "one success wipes the slate"
    );
    let feed = db.with(|conn| repo::get_feed(conn, id)).unwrap();
    assert!(feed.last_synced_at.is_some());
    assert_eq!(feed.last_error, None);
}

#[test]
fn renaming_a_folder_onto_an_existing_name_is_refused() {
    // Otherwise create_folder and rename_folder disagree: the former merges
    // `News` into `news`, the latter would sit a second one beside it, and
    // find_folder_by_name then returns whichever row SQLite picks.
    let db = fixture();
    let folders = db.with(repo::list_folders).unwrap();
    let dev = folders.iter().find(|f| f.name == "dev").unwrap();

    for attempt in ["design", "DESIGN", "  Design  "] {
        assert!(
            db.with(|conn| repo::rename_folder(conn, dev.id, attempt))
                .is_err(),
            "renaming onto {attempt:?} should be refused"
        );
    }

    // The folder is untouched, and the collision is not created.
    let folders = db.with(repo::list_folders).unwrap();
    assert_eq!(folders.iter().filter(|f| f.name == "dev").count(), 1);
    assert_eq!(folders.len(), 2);
}

#[test]
fn a_folder_can_be_recased_without_colliding_with_itself() {
    let db = fixture();
    let folders = db.with(repo::list_folders).unwrap();
    let dev = folders.iter().find(|f| f.name == "dev").unwrap();

    db.with(|conn| repo::rename_folder(conn, dev.id, "Dev"))
        .unwrap();
    let folders = db.with(repo::list_folders).unwrap();
    assert!(folders.iter().any(|f| f.name == "Dev"));
}

#[test]
fn edits_to_a_missing_row_report_not_found_rather_than_success() {
    // The user asked for a change and it did not happen; claiming success
    // leaves the UI silently reverting with nothing to explain it.
    let db = fixture();
    let missing = 9999;
    let is_not_found =
        |r: crate::error::Result<()>| matches!(r, Err(crate::error::AppError::NotFound));

    assert!(is_not_found(
        db.with(|conn| repo::rename_feed(conn, missing, "x"))
    ));
    assert!(is_not_found(
        db.with(|conn| repo::move_feed(conn, missing, None))
    ));
    assert!(is_not_found(
        db.with(|conn| repo::rename_folder(conn, missing, "x"))
    ));
}

#[test]
fn deletes_and_ui_state_writes_stay_silent_for_a_missing_row() {
    // Both are idempotent: the caller wanted the row gone, and it is. Erroring
    // would make the ordinary race of acting on a stale sidebar look like a bug.
    let db = fixture();
    let missing = 9999;

    assert!(db.with(|conn| repo::remove_feed(conn, missing)).is_ok());
    assert!(db.with(|conn| repo::delete_folder(conn, missing)).is_ok());
    assert!(
        db.with(|conn| repo::set_folder_collapsed(conn, missing, true))
            .is_ok()
    );
}

#[test]
fn a_feed_url_that_differs_only_cosmetically_is_recognised_as_a_duplicate() {
    let db = fixture();
    // The fixture subscribes to https://hn.example/feed.
    for equivalent in [
        "https://hn.example/feed/",    // trailing slash
        "https://HN.EXAMPLE/feed",     // shouted host
        "HTTPS://hn.example/feed",     // shouted scheme
        "https://hn.example/feed#top", // fragment, never sent to the server
        "  https://hn.example/feed  ", // stray whitespace
        "https://hn.example:443/feed", // the scheme's default port, spelled out
    ] {
        assert!(
            db.with(|conn| repo::find_feed_by_url(conn, equivalent))
                .unwrap()
                .is_some(),
            "{equivalent} should match the feed already subscribed"
        );
        assert!(
            matches!(
                db.with(|conn| repo::insert_feed(conn, "dupe", equivalent, None, None)),
                Err(crate::error::AppError::DuplicateFeed(_))
            ),
            "{equivalent} should be refused as a duplicate"
        );
    }
}

#[test]
fn feeds_that_genuinely_differ_are_still_distinct() {
    let db = fixture();
    for distinct in [
        "https://hn.example/feed2",           // different path
        "https://hn.example/feed?format=rss", // query strings are meaningful
        "http://hn.example/feed",             // a different scheme may be a different server
        "https://www.hn.example/feed",        // www is not folded away
        "https://other.example/feed",
        "https://hn.example:8443/feed", // another port is another server
    ] {
        assert!(
            db.with(|conn| repo::find_feed_by_url(conn, distinct))
                .unwrap()
                .is_none(),
            "{distinct} should not match an existing feed"
        );
    }
}

#[test]
fn ui_state_round_trips_and_overwrites() {
    let db = Db::open_in_memory().unwrap();
    db.with(|conn| {
        assert_eq!(repo::get_ui_state(conn, "filter")?, None);
        repo::set_ui_state(conn, "filter", "all")?;
        assert_eq!(repo::get_ui_state(conn, "filter")?.as_deref(), Some("all"));
        repo::set_ui_state(conn, "filter", "starred")?;
        assert_eq!(
            repo::get_ui_state(conn, "filter")?.as_deref(),
            Some("starred")
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn full_text_opt_in_preserves_the_original_and_forgets_changed_links() {
    let db = fixture();
    db.with(|conn| {
        let id = 1;
        let original = repo::get_article(conn, id)?;
        let feed_id = original.feed_id;
        assert!(!repo::get_feed(conn, feed_id)?.fetch_full_content);
        assert!(repo::claim_extraction_candidates(conn, feed_id, 4)?.is_empty());

        repo::set_fetch_full_content(conn, feed_id, true)?;
        let candidates = repo::claim_extraction_candidates(conn, feed_id, 4)?;
        let candidate = candidates.iter().find(|a| a.id == id).unwrap();
        assert!(repo::claim_extraction_candidates(conn, feed_id, 4)?.is_empty());
        repo::store_extracted_html(conn, feed_id, candidate, "<p>Full article</p>")?;
        let article = repo::get_article(conn, id)?;
        assert_eq!(article.body_html(), Some("<p>Full article</p>"));
        assert_eq!(article.content_html, original.content_html);

        repo::set_fetch_full_content(conn, feed_id, false)?;
        assert_eq!(
            repo::get_article(conn, id)?.body_html(),
            original.body_html()
        );
        repo::set_fetch_full_content(conn, feed_id, true)?;
        assert_eq!(
            repo::get_article(conn, id)?.body_html(),
            Some("<p>Full article</p>")
        );

        repo::upsert_article(
            conn,
            feed_id,
            &IncomingArticle {
                guid: "rust-sync".into(),
                title: article.title,
                url: Some("https://example.com/new".into()),
                author: article.author,
                published_at: article.published_at,
                content_html: article.content_html,
                summary: article.summary,
            },
        )?;
        repo::store_extracted_html(conn, feed_id, candidate, "<p>Stale article</p>")?;
        assert!(repo::get_article(conn, id)?.extracted_html.is_none());
        assert_eq!(
            repo::claim_extraction_candidates(conn, feed_id, 4)?[0].id,
            id
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn undo_scope_read_restores_only_unchanged_rows_marked_by_that_operation() {
    let db = fixture();
    db.with(|conn| {
        let feed_id = repo::get_article(conn, 1)?.feed_id;
        let marked = repo::mark_filter_read_with_undo(conn, Filter::Feed { id: feed_id })?;
        assert_eq!(marked.count(), 1);
        assert!(repo::get_article(conn, 1)?.is_read);
        assert_eq!(marked.undo(conn)?, 1);
        assert!(!repo::get_article(conn, 1)?.is_read);
        assert!(repo::get_article(conn, 2)?.is_read);
        assert!(!repo::get_article(conn, 3)?.is_read);
        assert_eq!(marked.undo(conn)?, 0);
        Ok(())
    })
    .unwrap();
}
