//! Feed content is third-party HTML that we render inside the app's own
//! webview, so it is sanitized here, once, before it is ever stored. The
//! frontend can then treat `content_html` as trusted-by-construction.
//!
//! This is the only place raw feed markup is handled. The app's CSP is a second
//! line of defence, not the first.

use std::collections::HashSet;

use ammonia::{Builder, UrlRelative};
use url::Url;

/// Cleans `html` and resolves relative URLs against `base` (the feed's site).
///
/// Without a base, relative links are dropped rather than left dangling —
/// a half-working link is worse than none.
pub fn sanitize(html: &str, base: Option<&Url>) -> String {
    let mut builder = Builder::default();

    // ammonia strips scripts, event handlers and unknown tags by default.
    // These are belt-and-braces for embedded content that its allowlist would
    // otherwise permit.
    builder.rm_tags([
        "iframe", "object", "embed", "form", "input", "button", "style",
    ]);

    // No javascript:/data:/file: URLs in feed content.
    let schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();
    builder.url_schemes(schemes);

    match base {
        Some(base) => builder.url_relative(UrlRelative::RewriteWithBase(base.clone())),
        None => builder.url_relative(UrlRelative::Deny),
    };

    builder.clean(html).to_string()
}

/// Plain text for summaries and search — strips markup entirely.
pub fn to_text(html: &str) -> String {
    let stripped = Builder::empty().clean(html).to_string();
    // Collapse the whitespace left behind by removed block tags.
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://example.com/blog/").unwrap()
    }

    #[test]
    fn strips_script_tags_and_their_contents() {
        let dirty = r#"<p>safe</p><script>alert("xss")</script>"#;
        let clean = sanitize(dirty, Some(&base()));
        assert_eq!(clean, "<p>safe</p>");
        assert!(!clean.contains("alert"));
    }

    #[test]
    fn strips_event_handler_attributes() {
        let clean = sanitize(r#"<p onclick="steal()">text</p>"#, Some(&base()));
        assert_eq!(clean, "<p>text</p>");
    }

    #[test]
    fn strips_javascript_urls() {
        let clean = sanitize(r#"<a href="javascript:alert(1)">click</a>"#, Some(&base()));
        assert!(!clean.contains("javascript:"));
    }

    #[test]
    fn strips_embedded_frames_and_forms() {
        let dirty = r#"<iframe src="https://evil.example"></iframe><form action="/x"><input name="p"></form><p>keep</p>"#;
        let clean = sanitize(dirty, Some(&base()));
        assert!(!clean.contains("iframe"));
        assert!(!clean.contains("form"));
        assert!(!clean.contains("input"));
        assert!(clean.contains("<p>keep</p>"));
    }

    #[test]
    fn resolves_relative_links_and_images_against_the_feed_site() {
        let dirty = r#"<a href="/post/1">link</a><img src="img/cover.png">"#;
        let clean = sanitize(dirty, Some(&base()));
        assert!(
            clean.contains(r#"href="https://example.com/post/1""#),
            "{clean}"
        );
        assert!(
            clean.contains(r#"src="https://example.com/blog/img/cover.png""#),
            "{clean}"
        );
    }

    #[test]
    fn leaves_absolute_urls_alone() {
        let dirty = r#"<a href="https://other.example/x">link</a>"#;
        let clean = sanitize(dirty, Some(&base()));
        assert!(clean.contains(r#"href="https://other.example/x""#));
    }

    #[test]
    fn drops_relative_links_when_the_feed_has_no_site_url() {
        let clean = sanitize(r#"<a href="/post/1">link</a>"#, None);
        assert!(!clean.contains("href"), "{clean}");
        assert!(clean.contains("link"), "link text is kept: {clean}");
    }

    #[test]
    fn keeps_the_markup_the_reader_styles() {
        let dirty = "<h2>Heading</h2><p>Body <strong>bold</strong> <em>em</em> <code>x</code></p>\
                     <blockquote><p>quote</p></blockquote><ul><li>item</li></ul><pre><code>fn f()</code></pre>";
        let clean = sanitize(dirty, Some(&base()));
        for tag in [
            "<h2>",
            "<p>",
            "<strong>",
            "<em>",
            "<code>",
            "<blockquote>",
            "<ul>",
            "<li>",
            "<pre>",
        ] {
            assert!(clean.contains(tag), "{tag} was dropped from: {clean}");
        }
    }

    #[test]
    fn to_text_strips_markup_and_collapses_whitespace() {
        assert_eq!(
            to_text("<p>one</p>\n\n  <p>two   three</p>"),
            "one two three"
        );
    }
}
