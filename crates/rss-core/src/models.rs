//! Types crossing the IPC boundary.
//!
//! These mirror `src/lib/types.ts` on the frontend. Everything serializes as
//! camelCase; when a field changes here, change it there too.

use serde::{Deserialize, Serialize};

/// Which articles the list pane is showing.
///
/// Serializes internally-tagged on `kind`, e.g. `{"kind":"feed","id":3}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Filter {
    All,
    Starred,
    Saved,
    Feed { id: i64 },
    Folder { id: i64 },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub collapsed: bool,
    pub sort_order: i64,
    /// Unread across every feed in this folder.
    pub unread_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub title: String,
    pub feed_url: String,
    pub site_url: Option<String>,
    /// Unix seconds; `None` until the feed syncs at least once.
    pub last_synced_at: Option<i64>,
    /// Last sync failure. Cleared on the next successful sync.
    pub last_error: Option<String>,
    pub sort_order: i64,
    pub unread_count: i64,
    pub fetch_full_content: bool,
}

/// A row in the list pane. Deliberately excludes the article body — the list
/// renders hundreds of these and never needs the content.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArticleListItem {
    pub id: i64,
    pub feed_id: i64,
    pub feed_title: String,
    pub title: String,
    /// Unix seconds.
    pub published_at: Option<i64>,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_saved: bool,
}

/// A full article for the reader pane.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArticleFull {
    pub id: i64,
    pub feed_id: i64,
    pub feed_title: String,
    pub folder_name: Option<String>,
    pub title: String,
    pub url: Option<String>,
    pub author: Option<String>,
    pub published_at: Option<i64>,
    /// Sanitized at ingest, so the frontend can render it directly.
    pub content_html: Option<String>,
    pub summary: Option<String>,
    /// Sanitized article-page content, available while the feed opts in.
    pub extracted_html: Option<String>,
    pub is_read: bool,
    pub is_starred: bool,
    pub is_saved: bool,
}

impl ArticleFull {
    pub fn web_url(&self) -> Option<&str> {
        self.url.as_deref().filter(|href| {
            url::Url::parse(href).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
        })
    }

    pub fn body_html(&self) -> Option<&str> {
        self.extracted_html
            .as_deref()
            .or(self.content_html.as_deref().filter(|body| !body.is_empty()))
            .or(self.summary.as_deref())
    }
}

/// Counts for the top bar filters and status bar. Always computed in SQL.
///
/// Per-feed and per-folder counts deliberately live on [`Feed`] and [`Folder`]
/// rather than being duplicated here — one source per number, so the sidebar
/// and top bar cannot disagree.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadSummary {
    pub total: i64,
    /// Total starred, not unread-starred — the sidebar shows a collection size.
    pub starred: i64,
    pub saved: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub feeds_added: usize,
    pub feeds_skipped: usize,
    pub folders_created: usize,
    pub errors: Vec<String>,
}

/* ---- Sync events (core -> shell) ---- */

/// Progress of a sync, sent on the channel given to [`crate::sync`].
///
/// One run is `Started`, then a `FeedUpdated` or `Error` per feed as each
/// finishes, then `Finished`. The GPUI app drains the channel on its foreground executor.
#[derive(Debug, Clone)]
pub enum SyncEvent {
    Started,
    FeedUpdated(SyncFeedUpdated),
    Finished(SyncFinished),
    Error(SyncErrorEvent),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncFeedUpdated {
    pub feed_id: i64,
    /// Articles inserted by this sync (not the feed's total unread).
    pub new_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncFinished {
    /// Unix seconds.
    pub synced_at: i64,
    pub feeds_synced: usize,
    pub feeds_failed: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncErrorEvent {
    /// `None` when the failure is not specific to one feed.
    pub feed_id: Option<i64>,
    pub message: String,
}
