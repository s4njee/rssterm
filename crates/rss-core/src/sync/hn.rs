//! Hacker News feed enrichment.
//!
//! The HN RSS feed ships minimal content: the article `url` is the external
//! story link, and the description body contains only a "Comments" link to the
//! HN discussion page. That link is redundant once the reader fetches the
//! comment thread itself, so it is dropped here; the HN item id is carried
//! forward as a hidden anchor the reader reads back to fetch comments.
//!
//! At sync time we only add the "Read full article" link and that hidden item id
//! marker (no network calls). Comments are fetched on demand via
//! [`fetch_comments_for_article`] when the user opens an article in the reader.

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::db::repo::IncomingArticle;

const HN_HOST: &str = "news.ycombinator.com";
const HN_API_ROOT: &str = "https://hacker-news.firebaseio.com/v0";
const API_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_TOP_COMMENTS: usize = 15;
const MAX_COMMENT_DEPTH: usize = 5;
const MAX_CHILDREN_PER_COMMENT: usize = 10;

fn hn_api_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("rssterm/", env!("CARGO_PKG_VERSION")))
            .timeout(API_TIMEOUT)
            .build()
            .expect("building HN API client cannot fail with a static config")
    })
}

/// Extracts the HN item id from a ycombinator link in the given HTML.
pub fn extract_hn_item_id(html: &str) -> Option<u64> {
    let lower = html.to_ascii_lowercase();
    let mut pos = 0;

    while let Some(start) = lower[pos..].find("href=\"") {
        let abs_start = pos + start + 6;
        if let Some(end) = html[abs_start..].find('"') {
            let url = &html[abs_start..abs_start + end];
            if let Some(id) = extract_item_id_from_url(url) {
                return Some(id);
            }
            pos = abs_start + end + 1;
        } else {
            break;
        }
    }
    None
}

fn extract_item_id_from_url(url: &str) -> Option<u64> {
    Url::parse(url).ok().and_then(|u| {
        if u.host_str() != Some(HN_HOST) || u.path() != "/item" {
            return None;
        }
        u.query_pairs()
            .find(|(k, _)| k == "id")
            .and_then(|(_, v)| v.parse().ok())
    })
}

/* ---- Sync-time enrichment (no network calls) ---- */

/// Adds the "Read full article" link to HN articles at sync time, and carries
/// the HN item id forward as a hidden anchor so the reader can fetch the
/// comment thread on demand. The feed's own "Comments" link is dropped — it is
/// redundant with the on-demand comment fetch. No API calls.
pub fn enrich_article(article: &mut IncomingArticle) {
    let body = article
        .content_html
        .as_deref()
        .or(article.summary.as_deref())
        .unwrap_or("");

    // The body's only link points at the HN discussion page; its id is what the
    // reader needs later to fetch comments, so pull it out before discarding the
    // body.
    let item_id = match extract_hn_item_id(body) {
        Some(id) => id,
        None => return,
    };

    let mut html = String::with_capacity(256);

    if let Some(url) = article.url.as_deref()
        && !url.contains(HN_HOST)
    {
        html.push_str("<div class=\"hn-story-link\">");
        html.push_str("<a href=\"");
        html.push_str(&quick_xml::escape::escape(url));
        html.push_str("\">read full article</a>");
        html.push_str("</div>");
    }

    // Hidden from view but kept in the markup: the reader detects HN articles
    // and fetches their comments by reading this href back, so it must stay.
    html.push_str("<a class=\"hn-item-id\" href=\"https://news.ycombinator.com/item?id=");
    html.push_str(&item_id.to_string());
    html.push_str("\"></a>");

    article.content_html = Some(html);
}

/* ---- On-demand comment fetching ---- */

/// A single HN comment, ready to render in the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HnComment {
    pub author: String,
    /// Sanitized HTML.
    pub text_html: String,
    pub time_ago: String,
    pub reply_count: usize,
    pub children: Vec<HnComment>,
}

/// Response from the on-demand comment fetch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HnCommentsResponse {
    pub total: u64,
    pub comments: Vec<HnComment>,
    pub hn_url: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct HnItem {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    time: Option<u64>,
    #[serde(default)]
    kids: Option<Vec<u64>>,
    #[serde(default)]
    descendants: Option<u64>,
    #[serde(default)]
    deleted: Option<bool>,
    #[serde(default)]
    dead: Option<bool>,
}

async fn fetch_item(id: u64) -> Option<HnItem> {
    let url = format!("{HN_API_ROOT}/item/{id}.json");
    let resp = hn_api_client().get(&url).send().await.ok()?;
    let item: HnItem = resp.json().await.ok()?;
    if item.deleted == Some(true) || item.dead == Some(true) {
        return None;
    }
    Some(item)
}

/// Fetches top-level comments for an HN story. Called on demand when the user
/// opens an article, not during sync.
pub async fn fetch_comments_for_article(content_html: &str) -> Option<HnCommentsResponse> {
    let item_id = extract_hn_item_id(content_html)?;
    fetch_comments(item_id).await
}

pub async fn fetch_comments(item_id: u64) -> Option<HnCommentsResponse> {
    let story = fetch_item(item_id).await?;
    let kids = story.kids.unwrap_or_default();
    let total = story.descendants.unwrap_or(kids.len() as u64);
    let hn_url = format!("https://{HN_HOST}/item?id={item_id}");

    if kids.is_empty() {
        return Some(HnCommentsResponse {
            total,
            comments: Vec::new(),
            hn_url,
        });
    }

    use std::sync::Arc;
    use tokio::sync::Semaphore;

    let limit = kids.len().min(MAX_TOP_COMMENTS);
    let semaphore = Arc::new(Semaphore::new(5));
    let mut tasks = tokio::task::JoinSet::new();

    for &kid in kids.iter().take(limit) {
        let semaphore = semaphore.clone();
        tasks.spawn(async move { fetch_comment_tree(kid, 0, semaphore).await });
    }

    let mut comments = Vec::new();
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some((ts, comment))) = result {
            comments.push((ts, comment));
        }
    }

    comments.sort_by_key(|(ts, _)| *ts);
    let comments = comments.into_iter().map(|(_, c)| c).collect();

    Some(HnCommentsResponse {
        total,
        comments,
        hn_url,
    })
}

use std::pin::Pin;

/// A comment and its replies, keyed by timestamp for sorting; `None` if the
/// item could not be fetched. Boxed because the fetch recurses.
type CommentTree = Pin<Box<dyn Future<Output = Option<(u64, HnComment)>> + Send>>;

fn fetch_comment_tree(
    id: u64,
    depth: usize,
    semaphore: std::sync::Arc<tokio::sync::Semaphore>,
) -> CommentTree {
    Box::pin(async move {
        let item = {
            let _permit = semaphore.acquire().await.expect("semaphore is open");
            fetch_item(id).await?
        };
        let text_html = sanitize_comment_text(item.text.as_deref().unwrap_or("[deleted]"));
        let kids = item.kids.unwrap_or_default();
        let reply_count = kids.len();

        let mut children = Vec::new();
        if depth < MAX_COMMENT_DEPTH && !kids.is_empty() {
            let limit = kids.len().min(MAX_CHILDREN_PER_COMMENT);
            let mut child_tasks = tokio::task::JoinSet::new();

            for &kid in kids.iter().take(limit) {
                let sem = semaphore.clone();
                child_tasks.spawn(fetch_comment_tree(kid, depth + 1, sem));
            }

            while let Some(result) = child_tasks.join_next().await {
                if let Ok(Some((ts, child))) = result {
                    children.push((ts, child));
                }
            }

            children.sort_by_key(|(ts, _)| *ts);
        }

        let children = children.into_iter().map(|(_, c)| c).collect();

        Some((
            item.time.unwrap_or(0),
            HnComment {
                author: item.by.unwrap_or_else(|| "unknown".into()),
                text_html,
                time_ago: time_ago(item.time.unwrap_or(0)),
                reply_count,
                children,
            },
        ))
    })
}

fn sanitize_comment_text(raw: &str) -> String {
    use ammonia::Builder;
    use std::collections::HashSet;

    let schemes: HashSet<&str> = ["http", "https"].into_iter().collect();
    Builder::default()
        .rm_tags([
            "script", "style", "iframe", "object", "embed", "form", "input", "button",
        ])
        .url_schemes(schemes)
        .clean(raw)
        .to_string()
}

fn time_ago(ts: u64) -> String {
    let now = chrono::Utc::now().timestamp() as u64;
    let diff = now.saturating_sub(ts);

    if diff < 60 {
        format!("{}s ago", diff)
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}
