//! Turns raw feed bytes into rows we can store. Handles RSS 0.9x/1.0/2.0, Atom
//! and JSON Feed uniformly — `feed-rs` normalizes the formats for us.

use feed_rs::model::Entry;
use sha2::{Digest, Sha256};
use url::Url;

use crate::db::repo::IncomingArticle;
use crate::error::{AppError, Result};
use crate::sync::sanitize;

/// One feed document, normalized and ready to store.
pub struct ParsedFeed {
    /// The feed's own title, used when subscribing.
    pub title: Option<String>,
    /// The human-facing site behind the feed; also the base for relative URLs.
    pub site_url: Option<String>,
    /// Entries in the order the feed listed them, already sanitized.
    pub articles: Vec<IncomingArticle>,
}

/// Parses a feed document of any supported format.
///
/// `bytes` is the raw response body and `feed_url` is where it came from, used
/// both to resolve relative links and to tell the feed's self-link apart from
/// the site it points at.
///
/// Article content is sanitized here, so everything in the returned
/// [`ParsedFeed`] is safe to store and later render. Nothing is written to the
/// database — the caller decides what is new.
///
/// # Errors
///
/// [`AppError::Parse`] if the bytes are not a feed at all, which is also how an
/// HTML page reaches the autodiscovery path in [`super::fetch`].
pub fn parse(bytes: &[u8], feed_url: &Url) -> Result<ParsedFeed> {
    // base_uri lets feed-rs resolve relative links in XML feeds against the
    // feed's own location.
    let parsed = feed_rs::parser::Builder::new()
        .base_uri(Some(feed_url.as_str()))
        .build()
        .parse(bytes)
        .map_err(|e: feed_rs::parser::ParseFeedError| AppError::Parse(e.to_string()))?;

    let site_url = site_url(&parsed, feed_url);
    let base = site_url.as_ref().and_then(|u| Url::parse(u).ok());

    let articles = parsed
        .entries
        .iter()
        .map(|entry| to_article(entry, base.as_ref()))
        .collect();

    Ok(ParsedFeed {
        title: parsed
            .title
            .map(|t| sanitize::to_text(&t.content))
            .filter(|t| !t.is_empty()),
        site_url,
        articles,
    })
}

/// The site the feed belongs to: its `alternate` link, ignoring the
/// self-referential link back to the feed document.
fn site_url(parsed: &feed_rs::model::Feed, feed_url: &Url) -> Option<String> {
    parsed
        .links
        .iter()
        .find(|link| link.rel.as_deref() == Some("alternate"))
        .or_else(|| {
            parsed
                .links
                .iter()
                .find(|link| link.rel.as_deref() != Some("self") && link.href != feed_url.as_str())
        })
        .map(|link| link.href.clone())
}

/// A stable identity for an entry, used to tell new articles from ones we have
/// already stored.
///
/// `feed-rs` reports the feed's own `<guid>`/`<id>` in `entry.id` when there is
/// one — that is the spec's identifier and the right answer. When the feed
/// omits it, feed-rs *generates* one: from the link and title if it can, and
/// otherwise a random UUID. A UUID would make the same entry look new on every
/// sync, so an entry with neither link nor title is hashed from its content
/// instead.
///
/// Known caveat: for a feed that ships no guid, feed-rs's generated id folds in
/// the title, so editing a title creates a second article. Living with that is
/// better than ignoring a guid the feed did declare.
fn derive_guid(entry: &Entry) -> String {
    let generated_uuid_fallback = entry.links.is_empty() && entry.title.is_none();
    if !entry.id.is_empty() && !generated_uuid_fallback {
        return entry.id.clone();
    }
    if let Some(link) = entry.links.first() {
        return link.href.clone();
    }

    let mut hasher = Sha256::new();
    hasher.update(
        entry
            .title
            .as_ref()
            .map(|t| t.content.as_str())
            .unwrap_or(""),
    );
    hasher.update(
        entry
            .content
            .as_ref()
            .and_then(|c| c.body.as_deref())
            .or_else(|| entry.summary.as_ref().map(|s| s.content.as_str()))
            .unwrap_or(""),
    );
    hasher.update(
        entry
            .published
            .or(entry.updated)
            .map(|d| d.timestamp().to_string())
            .unwrap_or_default(),
    );
    // sha2 0.11 returns a byte array that does not implement LowerHex.
    let digest = hasher.finalize();
    let mut hex = String::from("sha256:");
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

fn to_article(entry: &Entry, base: Option<&Url>) -> IncomingArticle {
    let content_html = entry
        .content
        .as_ref()
        .and_then(|c| c.body.as_deref())
        .map(|body| sanitize::sanitize(body, base))
        .filter(|s| !s.trim().is_empty());

    let summary = entry
        .summary
        .as_ref()
        .map(|s| sanitize::sanitize(&s.content, base))
        .filter(|s| !s.trim().is_empty());

    IncomingArticle {
        guid: derive_guid(entry),
        // Titles are rendered as text, so strip any markup the feed put in one.
        title: entry
            .title
            .as_ref()
            .map(|t| sanitize::to_text(&t.content))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "(untitled)".to_string()),
        url: entry.links.first().map(|l| l.href.clone()),
        author: entry
            .authors
            .first()
            .map(|a| a.name.clone())
            .filter(|n| !n.is_empty()),
        // `published` is when it was written; `updated` is the best stand-in
        // for feeds that only report edits.
        published_at: entry.published.or(entry.updated).map(|d| d.timestamp()),
        content_html,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_url() -> Url {
        Url::parse("https://example.com/feed.xml").unwrap()
    }

    const RSS2: &str = r#"<?xml version="1.0"?>
    <rss version="2.0">
      <channel>
        <title>Example Blog</title>
        <link>https://example.com/</link>
        <item>
          <title>First post</title>
          <link>https://example.com/first</link>
          <guid isPermaLink="false">tag:example.com,2024:1</guid>
          <pubDate>Mon, 06 Jan 2025 10:00:00 GMT</pubDate>
          <author>ada@example.com (Ada)</author>
          <description>&lt;p&gt;Hello &lt;b&gt;world&lt;/b&gt;&lt;/p&gt;</description>
        </item>
      </channel>
    </rss>"#;

    const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
    <feed xmlns="http://www.w3.org/2005/Atom">
      <title>Atom Example</title>
      <link rel="self" href="https://example.com/feed.xml"/>
      <link rel="alternate" href="https://example.com/"/>
      <entry>
        <title>Atom post</title>
        <id>urn:uuid:1225c695-cfb8-4ebb-aaaa-80da344efa6a</id>
        <link href="https://example.com/atom-post"/>
        <updated>2025-01-06T10:00:00Z</updated>
        <author><name>Grace</name></author>
        <content type="html">&lt;p&gt;Atom body&lt;/p&gt;</content>
      </entry>
    </feed>"#;

    const JSON_FEED: &str = r#"{
      "version": "https://jsonfeed.org/version/1.1",
      "title": "JSON Example",
      "home_page_url": "https://example.com/",
      "feed_url": "https://example.com/feed.json",
      "items": [
        {
          "id": "json-1",
          "url": "https://example.com/json-post",
          "title": "JSON post",
          "content_html": "<p>JSON body</p>",
          "date_published": "2025-01-06T10:00:00Z"
        }
      ]
    }"#;

    #[test]
    fn parses_rss2() {
        let feed = parse(RSS2.as_bytes(), &feed_url()).unwrap();
        assert_eq!(feed.title.as_deref(), Some("Example Blog"));
        assert_eq!(feed.site_url.as_deref(), Some("https://example.com/"));
        assert_eq!(feed.articles.len(), 1);

        let article = &feed.articles[0];
        assert_eq!(article.title, "First post");
        assert_eq!(article.url.as_deref(), Some("https://example.com/first"));
        assert_eq!(
            article.guid, "tag:example.com,2024:1",
            "the feed's own guid wins"
        );
        assert!(article.published_at.is_some());
    }

    #[test]
    fn parses_atom() {
        let feed = parse(ATOM.as_bytes(), &feed_url()).unwrap();
        assert_eq!(feed.title.as_deref(), Some("Atom Example"));
        // The self link must not be mistaken for the site.
        assert_eq!(feed.site_url.as_deref(), Some("https://example.com/"));

        let article = &feed.articles[0];
        assert_eq!(article.title, "Atom post");
        assert_eq!(
            article.guid,
            "urn:uuid:1225c695-cfb8-4ebb-aaaa-80da344efa6a"
        );
        assert_eq!(article.author.as_deref(), Some("Grace"));
        assert!(
            article
                .content_html
                .as_deref()
                .unwrap()
                .contains("Atom body")
        );
    }

    #[test]
    fn parses_json_feed() {
        let feed = parse(JSON_FEED.as_bytes(), &feed_url()).unwrap();
        assert_eq!(feed.title.as_deref(), Some("JSON Example"));
        let article = &feed.articles[0];
        assert_eq!(article.title, "JSON post");
        assert!(
            article
                .content_html
                .as_deref()
                .unwrap()
                .contains("JSON body")
        );
    }

    #[test]
    fn guid_is_stable_across_reparses() {
        let first = parse(RSS2.as_bytes(), &feed_url()).unwrap();
        let second = parse(RSS2.as_bytes(), &feed_url()).unwrap();
        assert_eq!(first.articles[0].guid, second.articles[0].guid);
    }

    #[test]
    fn entry_without_link_or_title_gets_a_stable_content_hash_not_a_uuid() {
        // feed-rs falls back to a random UUID for such entries; ours must not
        // change between syncs or the article would reappear as new forever.
        let xml = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel><title>T</title>
          <item><description>body with no title and no link</description></item>
        </channel></rss>"#;

        let first = parse(xml.as_bytes(), &feed_url()).unwrap();
        let second = parse(xml.as_bytes(), &feed_url()).unwrap();
        assert!(
            first.articles[0].guid.starts_with("sha256:"),
            "{}",
            first.articles[0].guid
        );
        assert_eq!(first.articles[0].guid, second.articles[0].guid);
    }

    #[test]
    fn entry_content_is_sanitized_at_parse_time() {
        let xml = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel><title>T</title><link>https://example.com/</link>
          <item>
            <title>Nasty</title>
            <link>https://example.com/nasty</link>
            <description>&lt;p&gt;ok&lt;/p&gt;&lt;script&gt;alert(1)&lt;/script&gt;</description>
          </item>
        </channel></rss>"#;

        let feed = parse(xml.as_bytes(), &feed_url()).unwrap();
        let article = &feed.articles[0];
        let body = article
            .content_html
            .as_deref()
            .or(article.summary.as_deref())
            .unwrap();
        assert!(!body.contains("script"), "{body}");
        assert!(!body.contains("alert"), "{body}");
    }

    #[test]
    fn markup_in_a_title_is_reduced_to_text() {
        let xml = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel><title>T</title>
          <item><title>&lt;b&gt;Bold&lt;/b&gt; title</title><link>https://example.com/b</link></item>
        </channel></rss>"#;
        let feed = parse(xml.as_bytes(), &feed_url()).unwrap();
        assert_eq!(feed.articles[0].title, "Bold title");
    }

    #[test]
    fn relative_urls_in_content_resolve_against_the_site() {
        let xml = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel><title>T</title><link>https://example.com/blog/</link>
          <item>
            <title>Rel</title><link>https://example.com/blog/rel</link>
            <description>&lt;img src="/img/a.png"&gt;</description>
          </item>
        </channel></rss>"#;
        let feed = parse(xml.as_bytes(), &feed_url()).unwrap();
        let body = feed.articles[0].summary.as_deref().unwrap();
        assert!(body.contains("https://example.com/img/a.png"), "{body}");
    }

    #[test]
    fn garbage_is_a_parse_error_not_a_panic() {
        let result = parse(b"this is not a feed at all", &feed_url());
        assert!(matches!(result, Err(AppError::Parse(_))));
    }

    #[test]
    fn an_html_page_is_a_parse_error() {
        let html = b"<!doctype html><html><body><h1>Not a feed</h1></body></html>";
        assert!(matches!(parse(html, &feed_url()), Err(AppError::Parse(_))));
    }
}
