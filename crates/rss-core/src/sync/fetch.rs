//! HTTP for feeds: conditional GET, sane limits, and discovering a feed from a
//! site URL.

use std::sync::OnceLock;
use std::time::Duration;

use url::Url;

use crate::error::{AppError, Result};

const USER_AGENT: &str = concat!("rssterm/", env!("CARGO_PKG_VERSION"));
const TIMEOUT: Duration = Duration::from_secs(15);
/// Feeds are text. Anything larger is a misconfiguration or a trap, and we
/// would rather fail one feed than exhaust memory.
const MAX_BODY_BYTES: u64 = 16 * 1024 * 1024;

/// One client for the whole app, so connections and DNS are pooled across syncs.
pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .expect("building the HTTP client cannot fail with a static config")
    })
}

pub enum FetchOutcome {
    /// The server says nothing changed since our stored validators.
    NotModified,
    Body {
        bytes: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
        /// Where we ended up, which may differ from the request after redirects.
        final_url: Url,
        content_type: Option<String>,
    },
}

/// GETs `url`, sending the stored validators so unchanged feeds cost one 304.
pub async fn fetch(
    url: &Url,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<FetchOutcome> {
    let mut request = client().get(url.clone());
    if let Some(etag) = etag {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    if let Some(last_modified) = last_modified {
        request = request.header(reqwest::header::IF_MODIFIED_SINCE, last_modified);
    }

    let mut response = request.send().await?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(FetchOutcome::NotModified);
    }
    if !response.status().is_success() {
        return Err(AppError::Network(format!(
            "{} returned {}",
            url,
            response.status()
        )));
    }

    if let Some(len) = response.content_length()
        && len > MAX_BODY_BYTES
    {
        return Err(AppError::Network(format!(
            "{url} is too large ({len} bytes)"
        )));
    }

    let header = |name: reqwest::header::HeaderName| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let etag = header(reqwest::header::ETAG);
    let last_modified = header(reqwest::header::LAST_MODIFIED);
    let content_type = header(reqwest::header::CONTENT_TYPE);
    let final_url = Url::parse(response.url().as_str()).unwrap_or_else(|_| url.clone());

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        // Servers can omit content-length or send a compressed body.
        if (bytes.len() + chunk.len()) as u64 > MAX_BODY_BYTES {
            return Err(AppError::Network(format!("{url} is too large")));
        }
        bytes.extend_from_slice(&chunk);
    }

    Ok(FetchOutcome::Body {
        bytes,
        etag,
        last_modified,
        final_url,
        content_type,
    })
}

/// Accepts what a user is likely to paste: with or without a scheme.
pub fn normalize_url(input: &str) -> Result<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidUrl("(empty)".into()));
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let url = Url::parse(&candidate).map_err(|_| AppError::InvalidUrl(input.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::InvalidUrl(format!(
            "{input} — feeds must be http or https"
        )));
    }
    Ok(url)
}

/// True when the bytes look like a feed rather than a web page.
fn looks_like_feed(bytes: &[u8], content_type: Option<&str>) -> bool {
    if let Some(ct) = content_type {
        let ct = ct.to_ascii_lowercase();
        if ct.contains("rss") || ct.contains("atom") || ct.contains("feed+json") {
            return true;
        }
        if ct.contains("text/html") {
            return false;
        }
    }
    // Content types lie often enough that the body gets a look too.
    let head: String = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    head.contains("<rss") || head.contains("<feed") || head.contains("jsonfeed.org")
}

/// Finds `<link rel="alternate" type="application/rss+xml">` in an HTML page.
///
/// Deliberately a scan rather than a full parse: we need one attribute set from
/// the head, and pulling in an HTML tree for it is not worth the weight.
fn discover_in_html(html: &str, base: &Url) -> Option<Url> {
    let lower = html.to_ascii_lowercase();
    let mut search_from = 0;

    while let Some(start) = lower[search_from..].find("<link").map(|i| search_from + i) {
        let end = lower[start..]
            .find('>')
            .map(|i| start + i + 1)
            .unwrap_or(lower.len());
        let tag = &lower[start..end];
        search_from = end;

        let is_alternate = tag.contains("rel=\"alternate\"") || tag.contains("rel='alternate'");
        let is_feed = tag.contains("application/rss+xml")
            || tag.contains("application/atom+xml")
            || tag.contains("application/feed+json");
        if !(is_alternate && is_feed) {
            continue;
        }

        // Read href off the original casing — URLs are case-sensitive.
        let original = &html[start..end];
        if let Some(href) = attribute(original, "href")
            && let Ok(url) = base.join(&href)
        {
            return Some(url);
        }
    }
    None
}

/// Pulls `name="value"` out of a tag, tolerating single or double quotes.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let key = format!("{name}=");
    let at = lower.find(&key)? + key.len();
    let rest = &tag[at..];
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let value = &rest[1..];
    let end = value.find(quote)?;
    Some(value[..end].to_string())
}

/// The feed at `url`, or the feed advertised by the page at `url`.
///
/// Returns the resolved feed URL and its bytes, so a caller that was handed a
/// site URL still ends up subscribing to the feed document.
pub async fn fetch_feed_or_discover(url: &Url) -> Result<(Url, Vec<u8>)> {
    let (bytes, final_url, content_type) = match fetch(url, None, None).await? {
        // No validators were sent, so a 304 here would be a server bug.
        FetchOutcome::NotModified => return Err(AppError::Network("unexpected 304".into())),
        FetchOutcome::Body {
            bytes,
            final_url,
            content_type,
            ..
        } => (bytes, final_url, content_type),
    };

    if looks_like_feed(&bytes, content_type.as_deref()) {
        return Ok((final_url, bytes));
    }

    let html = String::from_utf8_lossy(&bytes);
    let discovered = discover_in_html(&html, &final_url)
        .ok_or_else(|| AppError::NoFeedFound(url.to_string()))?;

    match fetch(&discovered, None, None).await? {
        FetchOutcome::NotModified => Err(AppError::Network("unexpected 304".into())),
        FetchOutcome::Body {
            bytes, final_url, ..
        } => Ok((final_url, bytes)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_url_adds_a_scheme_when_the_user_omits_one() {
        assert_eq!(
            normalize_url("example.com/feed").unwrap().as_str(),
            "https://example.com/feed"
        );
    }

    #[test]
    fn normalize_url_keeps_an_explicit_scheme() {
        assert_eq!(
            normalize_url("http://example.com/feed").unwrap().as_str(),
            "http://example.com/feed"
        );
    }

    #[test]
    fn normalize_url_rejects_non_http_schemes() {
        for input in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ftp://example.com",
        ] {
            assert!(
                matches!(normalize_url(input), Err(AppError::InvalidUrl(_))),
                "{input}"
            );
        }
    }

    #[test]
    fn normalize_url_rejects_blank_input() {
        assert!(matches!(normalize_url("   "), Err(AppError::InvalidUrl(_))));
    }

    #[test]
    fn detects_feeds_by_content_type_and_by_body() {
        assert!(looks_like_feed(b"<?xml?><rss version=\"2.0\">", None));
        assert!(looks_like_feed(b"<?xml?><feed xmlns=\"...\">", None));
        assert!(looks_like_feed(b"{}", Some("application/feed+json")));
        assert!(looks_like_feed(
            b"anything",
            Some("application/rss+xml; charset=utf-8")
        ));
    }

    #[test]
    fn an_html_page_is_not_mistaken_for_a_feed() {
        assert!(!looks_like_feed(
            b"<!doctype html><html><head><title>Blog</title>",
            Some("text/html; charset=utf-8")
        ));
    }

    #[test]
    fn discovers_an_rss_link_from_a_page() {
        let html = r#"<!doctype html><html><head>
            <link rel="stylesheet" href="/style.css">
            <link rel="alternate" type="application/rss+xml" title="RSS" href="/feed.xml">
        </head><body></body></html>"#;
        let base = Url::parse("https://example.com/blog").unwrap();
        assert_eq!(
            discover_in_html(html, &base).unwrap().as_str(),
            "https://example.com/feed.xml"
        );
    }

    #[test]
    fn discovers_atom_and_json_feed_links() {
        let base = Url::parse("https://example.com/").unwrap();
        let atom = r#"<link rel="alternate" type="application/atom+xml" href="/atom.xml">"#;
        assert_eq!(
            discover_in_html(atom, &base).unwrap().as_str(),
            "https://example.com/atom.xml"
        );
        let json = r#"<link rel="alternate" type="application/feed+json" href="/feed.json">"#;
        assert_eq!(
            discover_in_html(json, &base).unwrap().as_str(),
            "https://example.com/feed.json"
        );
    }

    #[test]
    fn discovery_handles_single_quotes_and_odd_casing() {
        let html = r#"<LINK REL='alternate' TYPE='application/rss+xml' HREF='/Feed.XML'>"#;
        let base = Url::parse("https://example.com/").unwrap();
        assert_eq!(
            discover_in_html(html, &base).unwrap().as_str(),
            "https://example.com/Feed.XML",
            "href casing must survive the case-insensitive scan"
        );
    }

    #[test]
    fn discovery_resolves_absolute_hrefs() {
        let html =
            r#"<link rel="alternate" type="application/rss+xml" href="https://cdn.example/f.xml">"#;
        let base = Url::parse("https://example.com/").unwrap();
        assert_eq!(
            discover_in_html(html, &base).unwrap().as_str(),
            "https://cdn.example/f.xml"
        );
    }

    #[test]
    fn discovery_ignores_non_feed_alternates() {
        let html = r#"<link rel="alternate" hreflang="fr" href="/fr/">"#;
        let base = Url::parse("https://example.com/").unwrap();
        assert!(discover_in_html(html, &base).is_none());
    }

    #[test]
    fn discovery_finds_nothing_in_a_plain_page() {
        let base = Url::parse("https://example.com/").unwrap();
        assert!(discover_in_html("<html><body>hi</body></html>", &base).is_none());
    }
}
