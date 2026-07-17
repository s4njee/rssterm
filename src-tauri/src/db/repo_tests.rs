//! Repository tests. Each builds a small in-memory database rather than using
//! the design seed, so the expectations stay readable.

use super::repo::{self, IncomingArticle};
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

fn titles(db: &Db, filter: Filter, search: Option<&str>) -> Vec<String> {
    db.with(|conn| repo::list_articles(conn, filter, search, 100, 0))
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
        .with(|conn| Ok(repo::list_articles(conn, Filter::All, Some("container"), 1, 0)?[0].id))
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
        .with(|conn| Ok(repo::list_articles(conn, Filter::All, Some("container"), 1, 0)?[0].id))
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
        .with(|conn| Ok(repo::list_articles(conn, Filter::All, Some("no folder"), 1, 0)?[0].id))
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
        .with(|conn| Ok(repo::list_articles(conn, Filter::All, Some("microservices"), 1, 0)?[0].id))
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
        db.with(|conn| repo::list_articles(conn, Filter::All, None, limit, offset))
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
