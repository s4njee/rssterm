//! What a sync reports on its [`SyncEvents`] channel (rssterm/plan-gpui.md §9).
//!
//! These run real syncs against a feed served from this process on 127.0.0.1,
//! and a closed port for the failure case, so they need no network.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

use super::*;
use crate::models::Filter;

const RSS: &str = r#"<?xml version="1.0"?>
<rss version="2.0"><channel>
  <title>Local</title><link>http://127.0.0.1/</link>
  <item><title>One</title><link>http://127.0.0.1/1</link><guid>local-1</guid></item>
  <item><title>Two</title><link>http://127.0.0.1/2</link><guid>local-2</guid></item>
</channel></rss>"#;

/// Serves [`RSS`] to every request on a fresh port; returns the feed URL.
fn serve_feed() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            // Read the request head; the body of a GET is empty.
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{RSS}",
                RSS.len()
            );
        }
    });
    url
}

/// A URL on a port nothing listens on: connecting fails at once.
fn dead_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
    drop(listener);
    url
}

fn db_with_feeds(urls: &[&str]) -> (Arc<Db>, Vec<i64>) {
    let db = Db::open_in_memory().unwrap();
    let ids = db
        .with(|conn| {
            urls.iter()
                .enumerate()
                .map(|(i, url)| repo::insert_feed(conn, &format!("feed {i}"), url, None, None))
                .collect::<Result<Vec<_>>>()
        })
        .unwrap();
    (Arc::new(db), ids)
}

fn drain(receiver: &async_channel::Receiver<SyncEvent>) -> Vec<SyncEvent> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[tokio::test]
async fn a_run_reports_start_each_feed_and_finish() {
    let (good, bad) = (serve_feed(), dead_url());
    let (db, ids) = db_with_feeds(&[&good, &bad]);
    let (events, receiver) = async_channel::unbounded();

    refresh_all(events, db.clone(), Arc::new(SyncGuard::default()), true).await;

    let got = drain(&receiver);
    assert!(matches!(got.first(), Some(SyncEvent::Started)), "{got:?}");
    assert!(
        matches!(
            got.last(),
            Some(SyncEvent::Finished(SyncFinished {
                feeds_synced: 1,
                feeds_failed: 1,
                ..
            }))
        ),
        "{got:?}"
    );
    // The two feeds finish in either order, but each reports exactly once.
    let middle = &got[1..got.len() - 1];
    assert_eq!(middle.len(), 2, "{got:?}");
    assert!(middle.iter().any(|e| matches!(
        e,
        SyncEvent::FeedUpdated(SyncFeedUpdated { feed_id, new_count: 2 }) if *feed_id == ids[0]
    )));
    assert!(middle.iter().any(|e| matches!(
        e,
        SyncEvent::Error(SyncErrorEvent { feed_id: Some(id), .. }) if *id == ids[1]
    )));

    // The failure is recorded on the feed too, not only sent.
    let bad_feed = db.with(|conn| repo::get_feed(conn, ids[1])).unwrap();
    assert!(bad_feed.last_error.is_some());
}

#[tokio::test]
async fn a_second_run_while_one_is_going_sends_nothing() {
    let (db, _) = db_with_feeds(&[&serve_feed()]);
    let guard = Arc::new(SyncGuard::default());
    let (events, receiver) = async_channel::unbounded();

    let _running = guard.try_acquire().expect("free");
    refresh_all(events, db, guard.clone(), true).await;

    assert!(drain(&receiver).is_empty());
}

#[tokio::test]
async fn refreshing_one_feed_reports_just_that_feed() {
    let (db, ids) = db_with_feeds(&[&serve_feed(), &serve_feed()]);
    let (events, receiver) = async_channel::unbounded();

    refresh_feed(events, db, ids[1]).await;

    let got = drain(&receiver);
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(matches!(
        got[1],
        SyncEvent::FeedUpdated(SyncFeedUpdated { feed_id, new_count: 2 }) if feed_id == ids[1]
    ));
}

#[tokio::test]
async fn a_closed_channel_does_not_stop_the_sync() {
    // The window went away mid-sync: the articles must still be stored.
    let (db, ids) = db_with_feeds(&[&serve_feed()]);
    let (events, receiver) = async_channel::unbounded();
    drop(receiver);

    refresh_all(events, db.clone(), Arc::new(SyncGuard::default()), true).await;

    let stored = db
        .with(|conn| {
            repo::count_articles(
                conn,
                repo::ListQuery {
                    filter: Filter::Feed { id: ids[0] },
                    search: None,
                    unread_only: false,
                    keep_id: None,
                },
            )
        })
        .unwrap();
    assert_eq!(stored, 2);
}
