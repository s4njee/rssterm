//! The model against a real (in-memory) database, and the keys through a real window.

use std::sync::Arc;

use gpui::{AppContext as _, Entity, TestAppContext};
use rss_core::db::{Db, repo};
use rss_core::models::{Filter, SyncEvent, SyncFinished};

use crate::model::AppModel;
use crate::workspace::Workspace;

struct Seeded {
    db: Arc<Db>,
    dev: i64,
    hn: i64,
    lobsters: i64,
}

/// A `dev` folder with Hacker News (5 articles) and Lobsters (3), and Stratechery (2) loose.
fn seed() -> Seeded {
    let db = Arc::new(Db::open_in_memory().unwrap());
    let (dev, hn, lobsters) = db
        .with(|c| {
            let dev = repo::create_folder(c, "dev")?;
            let hn =
                repo::insert_feed(c, "Hacker News", "https://hn.example/rss", None, Some(dev))?;
            let lobsters =
                repo::insert_feed(c, "Lobsters", "https://lobste.example/rss", None, Some(dev))?;
            let strat =
                repo::insert_feed(c, "Stratechery", "https://strat.example/feed", None, None)?;
            for (feed, n) in [(hn, 5), (lobsters, 3), (strat, 2)] {
                for i in 0..n {
                    add(c, feed, i)?;
                }
            }
            Ok((dev, hn, lobsters))
        })
        .unwrap();
    Seeded {
        db,
        dev,
        hn,
        lobsters,
    }
}

fn add(c: &rusqlite::Connection, feed: i64, i: i64) -> rss_core::error::Result<bool> {
    repo::upsert_article(
        c,
        feed,
        &repo::IncomingArticle {
            guid: format!("{feed}-{i}"),
            title: format!("feed {feed} article {i}"),
            url: Some(format!("https://example.com/{feed}/{i}")),
            author: None,
            // Interleaved, so newest-first mixes the feeds.
            published_at: Some(1_700_000_000 + i * 1000 + feed),
            content_html: None,
            summary: None,
        },
    )
}

fn model(db: &Arc<Db>, cx: &mut TestAppContext) -> Entity<AppModel> {
    let model = cx.new(|cx| AppModel::new(db.clone(), None, None, cx));
    cx.run_until_parked();
    model
}

/// What the database says, to hold the model's optimistic numbers against.
/// The unread total, then `(id, unread)` for each feed and each folder.
type Counts = (i64, Vec<(i64, i64)>, Vec<(i64, i64)>);

fn truth(db: &Db) -> Counts {
    db.with(|c| {
        Ok((
            repo::unread_summary(c)?.total,
            repo::list_feeds(c)?
                .into_iter()
                .map(|f| (f.id, f.unread_count))
                .collect(),
            repo::list_folders(c)?
                .into_iter()
                .map(|f| (f.id, f.unread_count))
                .collect(),
        ))
    })
    .unwrap()
}

fn shown(m: &AppModel) -> Counts {
    (
        m.summary.total,
        m.feeds.iter().map(|f| (f.id, f.unread_count)).collect(),
        m.folders.iter().map(|f| (f.id, f.unread_count)).collect(),
    )
}

#[gpui::test]
fn the_first_load_shows_every_article_and_the_counts(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    model.read_with(cx, |m, _| {
        assert!(m.loaded);
        assert_eq!(m.rows.len(), 10);
        assert!(
            m.rows
                .windows(2)
                .all(|w| w[0].published_at >= w[1].published_at),
            "newest first"
        );
        assert_eq!(m.summary.total, 10);
        assert_eq!(m.folder(s.dev).unwrap().unread_count, 8);
        assert_eq!(m.feed(s.hn).unwrap().unread_count, 5);
        assert_eq!(m.selected, None);
        assert_eq!(shown(m), truth(&s.db));
    });
}

#[gpui::test]
fn opening_an_article_reads_it_and_every_count_follows(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    model.update(cx, |m, cx| m.select(0, cx));
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        let row = &m.rows[0];
        assert!(row.is_read);
        assert_eq!(m.summary.total, 9);
        assert_eq!(m.article.as_ref().map(|a| a.id), Some(row.id));
        // The optimistic numbers are the database's.
        assert_eq!(shown(m), truth(&s.db));
    });

    // `m` twice puts it back.
    model.update(cx, |m, cx| m.toggle_read(cx));
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert!(!m.rows[0].is_read);
        assert_eq!(m.summary.total, 10);
        assert_eq!(shown(m), truth(&s.db));
    });
}

#[gpui::test]
fn moving_is_clamped_at_both_ends(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    let selected = |cx: &mut TestAppContext| model.read_with(cx, |m, _| m.selected);

    // Nothing selected: up starts at the bottom.
    model.update(cx, |m, cx| m.move_by(-1, cx));
    assert_eq!(selected(cx), Some(9));
    model.update(cx, |m, cx| m.move_by(1, cx));
    assert_eq!(selected(cx), Some(9));
    model.update(cx, |m, cx| m.select_first(cx));
    model.update(cx, |m, cx| m.move_by(-1, cx));
    assert_eq!(selected(cx), Some(0));
    model.update(cx, |m, cx| m.select_last(cx));
    assert_eq!(selected(cx), Some(9));
}

#[gpui::test]
fn unread_only_keeps_the_open_article_until_you_move_on(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    model.update(cx, |m, cx| {
        m.toggle_unread_only(cx);
    });
    cx.run_until_parked();
    model.update(cx, |m, cx| m.select(0, cx));
    cx.run_until_parked();
    let first = model.read_with(cx, |m, _| m.rows[0].id);

    // A reload (a sync, say) keeps the read row you are on.
    model.update(cx, |m, cx| m.reload_list(cx));
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert_eq!(m.rows.len(), 10);
        assert_eq!(m.selected_row().map(|r| r.id), Some(first));
    });

    // Once you move on, it goes at the next reload.
    model.update(cx, |m, cx| m.move_by(1, cx));
    cx.run_until_parked();
    model.update(cx, |m, cx| m.reload_list(cx));
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert_eq!(m.rows.len(), 9);
        assert!(m.rows.iter().all(|r| r.id != first));
        assert_eq!(m.selected, Some(0), "the selection followed its row");
    });
}

#[gpui::test]
fn filters_narrow_the_list_and_up_widens_it(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    let rows = |cx: &mut TestAppContext| model.read_with(cx, |m, _| (m.filter, m.rows.len()));

    model.update(cx, |m, cx| {
        m.set_filter(Filter::Feed { id: s.lobsters }, cx)
    });
    cx.run_until_parked();
    assert_eq!(rows(cx), (Filter::Feed { id: s.lobsters }, 3));
    model.update(cx, |m, cx| m.go_up(cx));
    cx.run_until_parked();
    assert_eq!(rows(cx), (Filter::Folder { id: s.dev }, 8));
    model.update(cx, |m, cx| m.go_up(cx));
    cx.run_until_parked();
    assert_eq!(rows(cx), (Filter::All, 10));

    model.update(cx, |m, cx| {
        m.select(0, cx);
        m.toggle_star(cx);
        m.set_filter(Filter::Starred, cx);
    });
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert_eq!(m.rows.len(), 1);
        assert_eq!(m.summary.starred, 1);
    });
}

#[gpui::test]
fn the_filter_and_selection_survive_a_restart(cx: &mut TestAppContext) {
    let s = seed();
    let first = model(&s.db, cx);
    first.update(cx, |m, cx| m.set_filter(Filter::Feed { id: s.hn }, cx));
    cx.run_until_parked();
    first.update(cx, |m, cx| m.select(2, cx));
    cx.run_until_parked();
    let id = first.read_with(cx, |m, _| m.selected_row().unwrap().id);

    let again = model(&s.db, cx);
    again.read_with(cx, |m, _| {
        assert_eq!(m.filter, Filter::Feed { id: s.hn });
        assert_eq!(m.selected, Some(2));
        assert_eq!(m.article.as_ref().map(|a| a.id), Some(id));
    });
}

#[gpui::test]
fn a_finished_sync_brings_in_new_articles(cx: &mut TestAppContext) {
    let s = seed();
    let model = model(&s.db, cx);
    model.update(cx, |m, cx| m.select(0, cx));
    cx.run_until_parked();
    let open = model.read_with(cx, |m, _| m.selected_row().unwrap().id);

    model.update(cx, |m, cx| m.on_sync_event(SyncEvent::Started, cx));
    assert!(model.read_with(cx, |m, _| m.sync.running));
    // A newer article lands while the sync runs.
    s.db.with(|c| {
        add(c, s.hn, 99)?;
        repo::mark_feed_synced(c, s.hn, None, None)
    })
    .unwrap();
    let synced_at =
        s.db.with(|c| Ok(repo::get_feed(c, s.hn)?.last_synced_at))
            .unwrap();
    model.update(cx, |m, cx| {
        m.on_sync_event(
            SyncEvent::Finished(SyncFinished {
                synced_at: 1_800_000_000,
                feeds_synced: 3,
                feeds_failed: 0,
            }),
            cx,
        )
    });
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert!(!m.sync.running);
        assert_eq!(m.sync.last, synced_at);
        assert_eq!(m.rows.len(), 11);
        assert_eq!(m.summary.total, 10, "9 left after reading one, and 1 new");
        // The new one is on top, and the article you had open is still selected.
        assert_eq!(m.selected_row().map(|r| r.id), Some(open));
        assert_eq!(m.selected, Some(1));
        assert_eq!(shown(m), truth(&s.db));
    });
}

#[gpui::test]
fn the_keys_drive_the_list(cx: &mut TestAppContext) {
    let s = seed();
    cx.update(crate::init);
    let model = model(&s.db, cx);
    let (_, window) = cx.add_window_view(|window, cx| Workspace::new(model.clone(), window, cx));
    let selected = |window: &mut gpui::VisualTestContext| {
        model.read_with(window, |m, _| (m.selected, m.unread_only))
    };

    window.simulate_keystrokes("j j j k");
    assert_eq!(selected(window), (Some(1), false));
    window.simulate_keystrokes("shift-g");
    assert_eq!(selected(window), (Some(9), false));
    window.simulate_keystrokes("g g");
    assert_eq!(selected(window), (Some(0), false));
    window.simulate_keystrokes("down down up");
    assert_eq!(selected(window), (Some(1), false));
    window.simulate_keystrokes("u");
    window.run_until_parked();
    assert!(selected(window).1);
    window.simulate_keystrokes("s d");
    window.run_until_parked();
    model.read_with(window, |m, _| {
        let row = m.selected_row().unwrap();
        assert!(row.is_starred && row.is_saved);
        assert_eq!((m.summary.starred, m.summary.saved), (1, 1));
    });
}

#[gpui::test]
fn search_and_dialogs_keep_article_shortcuts_out_of_text_fields(cx: &mut TestAppContext) {
    let s = seed();
    cx.update(crate::init);
    let model = model(&s.db, cx);
    let (_, window) = cx.add_window_view(|window, cx| Workspace::new(model.clone(), window, cx));

    window.simulate_keystrokes("/");
    window.run_until_parked();
    window.simulate_input("lobsters");
    window.run_until_parked();
    model.read_with(window, |m, _| {
        assert_eq!(m.search, "lobsters");
        assert_eq!(m.rows.len(), 3);
        assert_eq!(m.selected, None);
    });
    window.simulate_keystrokes("enter j");
    window.run_until_parked();
    assert_eq!(model.read_with(window, |m, _| m.selected), Some(0));

    window.simulate_keystrokes("a s");
    window.run_until_parked();
    assert_eq!(model.read_with(window, |m, _| m.summary.starred), 0);
    window.simulate_keystrokes("escape s");
    window.run_until_parked();
    assert_eq!(model.read_with(window, |m, _| m.summary.starred), 1);

    window.simulate_keystrokes("escape");
    window.run_until_parked();
    assert_eq!(model.read_with(window, |m, _| m.rows.len()), 10);
}
