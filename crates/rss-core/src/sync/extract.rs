//! Best-effort readability extraction for feeds that opt in.

use std::net::IpAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use dom_smoothie::{Config, Readability};
use reqwest::{Client, Response, StatusCode, dns};
use url::{Host, Url};

use crate::db::{Db, repo};
use crate::error::Result;
use crate::sync::sanitize::{sanitize, to_text};

const PAGE_BYTES: usize = 2 * 1024 * 1024;
const ROBOTS_BYTES: usize = 512 * 1024;
const PAGE_BUDGET: i64 = 4;
const DEADLINE: Duration = Duration::from_secs(12);
const AGENT: &str = "rssterm";

/// Article links are publisher-controlled. Resolve only public addresses and
/// use those addresses directly, including when following a redirect.
struct PublicDns;

impl dns::Resolve for PublicDns {
    fn resolve(&self, name: dns::Name) -> dns::Resolving {
        Box::pin(async move {
            let answers = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let addresses: Vec<_> = answers.filter(|addr| public_address(addr.ip())).collect();
            if addresses.is_empty() {
                return Err(std::io::Error::other("article host has no public address").into());
            }
            Ok(Box::new(addresses.into_iter()) as dns::Addrs)
        })
    }
}

fn public_address(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => {
            let [first, second, third, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && !matches!(
                    (first, second, third),
                    (0 | 224..=255, _, _) | (100, 64..=127, _) | (192, 0, 0) | (198, 18 | 19, _)
                )
        }
        IpAddr::V6(ip) => {
            let [first, second, ..] = ip.segments();
            matches!(first, 0x2000..=0x3fff) && (first, second) != (0x2001, 0x0db8)
        }
    }
}

fn public_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && match url.host() {
            Some(Host::Domain(name)) => {
                name.contains('.') && !name.trim_end_matches('.').ends_with(".local")
            }
            Some(Host::Ipv4(ip)) => public_address(ip.into()),
            Some(Host::Ipv6(ip)) => public_address(ip.into()),
            None => false,
        }
}

fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .dns_resolver(Arc::new(PublicDns))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(DEADLINE)
            .user_agent(concat!("rssterm/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("static HTTP configuration")
    })
}

fn next_url(url: &Url, response: &Response) -> Option<Url> {
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()?;
    let next = url.join(location).ok()?;
    public_url(&next).then_some(next)
}

async fn bounded_body(mut response: Response, limit: usize) -> Option<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > limit {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

async fn robots_rules(article: &Url) -> Option<String> {
    let mut url = article.join("/robots.txt").ok()?;
    for _ in 0..=5 {
        let response = client().get(url.clone()).send().await.ok()?;
        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::GONE => return Some(String::new()),
            code if code.is_success() => {
                return Some(
                    String::from_utf8_lossy(&bounded_body(response, ROBOTS_BYTES).await?)
                        .into_owned(),
                );
            }
            code if code.is_redirection() => url = next_url(&url, &response)?,
            _ => return None,
        }
    }
    None
}

async fn download(mut url: Url) -> Option<(Url, String)> {
    if !public_url(&url) {
        return None;
    }
    let mut origin = url.origin();
    let mut robots = robots_rules(&url).await?;
    for _ in 0..=5 {
        if url.origin() != origin {
            origin = url.origin();
            robots = robots_rules(&url).await?;
        }
        if !robotstxt::DefaultMatcher::default().one_agent_allowed_by_robots(
            &robots,
            AGENT,
            url.as_str(),
        ) {
            return None;
        }
        let response = client().get(url.clone()).send().await.ok()?;
        if response.status().is_redirection() {
            url = next_url(&url, &response)?;
            continue;
        }
        if !response.status().is_success() {
            return None;
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)?
            .to_str()
            .ok()?;
        let mut fields = content_type.split(';');
        let mime = fields.next()?.trim().to_ascii_lowercase();
        if !matches!(mime.as_str(), "text/html" | "application/xhtml+xml") {
            return None;
        }
        let charset = fields
            .find_map(|field| {
                let (key, value) = field.split_once('=')?;
                key.trim()
                    .eq_ignore_ascii_case("charset")
                    .then(|| {
                        encoding_rs::Encoding::for_label(value.trim().trim_matches('"').as_bytes())
                    })
                    .flatten()
            })
            .unwrap_or(encoding_rs::UTF_8);
        let bytes = bounded_body(response, PAGE_BYTES).await?;
        let (html, _, _) = charset.decode(&bytes);
        return Some((url, html.into_owned()));
    }
    None
}

fn extract(html: &str, url: &Url, original: &str) -> Option<String> {
    let config = Config {
        max_elements_to_parse: 60_000,
        disable_json_ld: true,
        strict_visibility: true,
        ..Config::default()
    };
    let mut reader = Readability::new(html, Some(url.as_str()), Some(config)).ok()?;
    let article = reader.parse().ok()?;
    let content = sanitize(&article.content, Some(url));
    let length = to_text(&content).chars().count();
    (length >= 120 && length > to_text(original).chars().count()).then_some(content)
}

pub async fn run(db: &Db, feed_id: i64) -> Result<()> {
    let candidates =
        db.with(|conn| repo::claim_extraction_candidates(conn, feed_id, PAGE_BUDGET))?;
    let mut tasks = tokio::task::JoinSet::new();
    for candidate in candidates {
        tasks.spawn(async move {
            let url = Url::parse(&candidate.url).ok()?;
            let (url, page) = tokio::time::timeout(DEADLINE, download(url)).await.ok()??;
            let original = candidate.original.clone();
            let content = tokio::task::spawn_blocking(move || extract(&page, &url, &original))
                .await
                .ok()??;
            Some((candidate, content))
        });
    }
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some((candidate, content))) = result {
            db.with(|conn| repo::store_extracted_html(conn, feed_id, &candidate, &content))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_preserves_content_without_page_chrome() {
        let paragraph = "The article explains how small readers stay useful offline. Its main body has enough prose to stand on its own. A link to the related notes provides more detail for curious readers.";
        let html = format!(
            "<html><head><title>Reading offline</title></head><body><nav>Skip navigation</nav><main><article><p>{paragraph} <a href='/notes'>Notes</a></p><p>{paragraph}</p><script>ignored()</script></article></main></body></html>"
        );
        let url = Url::parse("https://example.org/story").unwrap();
        let content = extract(&html, &url, "Short summary").unwrap();
        assert!(content.contains(paragraph));
        assert!(content.contains("https://example.org/notes"));
        assert!(!content.contains("Skip navigation"));
        assert!(!content.contains("ignored"));
        assert!(extract(&html, &url, &paragraph.repeat(6)).is_none());
    }

    #[test]
    fn automatic_fetch_only_accepts_public_web_addresses() {
        for url in [
            "http://127.0.0.1/",
            "http://169.254.169.254/",
            "http://[::ffff:127.0.0.1]/",
            "https://reader.local/",
            "https://user:pass@example.org/",
            "file:///tmp/x",
        ] {
            assert!(!public_url(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(public_url(
            &Url::parse("https://example.org/article").unwrap()
        ));
    }
}
