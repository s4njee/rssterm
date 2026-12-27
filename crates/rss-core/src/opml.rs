//! OPML import/export — the portable format every other reader speaks.
//!
//! rssterm's model is one level of folders, but OPML permits arbitrary
//! nesting. On import, feeds are filed under their *outermost* enclosing
//! outline, which keeps a deep export from Feedly or NetNewsWire landing as a
//! flat, recognizable folder list.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::error::{AppError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpmlFeed {
    /// The outermost outline this feed sat under, if any.
    pub folder: Option<String>,
    pub title: String,
    pub xml_url: String,
    pub html_url: Option<String>,
}

/// Case-insensitive attribute lookup — OPML in the wild is inconsistent about
/// `xmlUrl` vs `xmlurl`.
fn attribute(event: &quick_xml::events::BytesStart, name: &str) -> Option<String> {
    event.attributes().flatten().find_map(|attr| {
        let key = String::from_utf8_lossy(attr.key.as_ref()).to_ascii_lowercase();
        if key != name.to_ascii_lowercase() {
            return None;
        }
        // OPML is UTF-8 in practice, so decode directly and unescape the
        // entities rather than threading the reader's Decoder down here.
        let raw = String::from_utf8_lossy(&attr.value);
        Some(
            quick_xml::escape::unescape(&raw)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| raw.into_owned()),
        )
    })
}

fn outline_title(event: &quick_xml::events::BytesStart) -> Option<String> {
    attribute(event, "title")
        .or_else(|| attribute(event, "text"))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// Extracts every feed from an OPML document.
pub fn parse_opml(xml: &str) -> Result<Vec<OpmlFeed>> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut feeds = Vec::new();
    // Titles of the outline elements we are currently inside.
    let mut stack: Vec<Option<String>> = Vec::new();
    let mut saw_opml = false;

    /// Records a feed if this outline carries an `xmlUrl`, and reports the
    /// outline's title so a container can be pushed onto the folder stack.
    fn visit(
        event: &quick_xml::events::BytesStart,
        stack: &[Option<String>],
        feeds: &mut Vec<OpmlFeed>,
    ) -> Option<String> {
        let title = outline_title(event);
        if let Some(xml_url) = attribute(event, "xmlurl").filter(|u| !u.trim().is_empty()) {
            feeds.push(OpmlFeed {
                // The outermost named ancestor becomes the folder.
                folder: stack.iter().flatten().next().cloned(),
                title: title.clone().unwrap_or_else(|| xml_url.clone()),
                xml_url: xml_url.trim().to_string(),
                html_url: attribute(event, "htmlurl"),
            });
        }
        title
    }

    let element_name = |event: &quick_xml::events::BytesStart| {
        String::from_utf8_lossy(event.name().as_ref()).to_ascii_lowercase()
    };

    loop {
        match reader
            .read_event()
            .map_err(|e| AppError::Parse(format!("invalid OPML: {e}")))?
        {
            // An opening tag may contain nested outlines, so it goes on the stack.
            Event::Start(event) => {
                let name = element_name(&event);
                if name == "opml" {
                    saw_opml = true;
                } else if name == "outline" {
                    let title = visit(&event, &stack, &mut feeds);
                    stack.push(title);
                }
            }
            // A self-closing tag has no children and no End event, so pushing
            // it would leave the stack permanently skewed.
            Event::Empty(event) => {
                let name = element_name(&event);
                if name == "opml" {
                    saw_opml = true;
                } else if name == "outline" {
                    visit(&event, &stack, &mut feeds);
                }
            }
            Event::End(event) => {
                if String::from_utf8_lossy(event.name().as_ref()).to_ascii_lowercase() == "outline"
                {
                    stack.pop();
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if !saw_opml {
        return Err(AppError::Parse("not an OPML document".into()));
    }
    Ok(feeds)
}

/// Applies parsed OPML entries to the database.
///
/// Feeds are inserted without being fetched: importing 200 subscriptions must
/// not block on 200 network round-trips. The next refresh fills them in.
pub fn import_feeds(
    conn: &rusqlite::Connection,
    entries: &[OpmlFeed],
) -> Result<crate::models::ImportReport> {
    let mut report = crate::models::ImportReport::default();

    for entry in entries {
        let folder_id = match entry.folder.as_deref() {
            Some(name) => {
                let existed = crate::db::repo::find_folder_by_name(conn, name)?.is_some();
                let id = crate::db::repo::create_folder(conn, name)?;
                if !existed {
                    report.folders_created += 1;
                }
                Some(id)
            }
            None => None,
        };

        match crate::db::repo::insert_feed(
            conn,
            &entry.title,
            &entry.xml_url,
            entry.html_url.as_deref(),
            folder_id,
        ) {
            Ok(_) => report.feeds_added += 1,
            // Re-importing an OPML you already have is normal, not an error.
            Err(AppError::DuplicateFeed(_)) => report.feeds_skipped += 1,
            Err(e) => report.errors.push(format!("{}: {e}", entry.title)),
        }
    }

    Ok(report)
}

/// Serializes subscriptions to OPML 2.0.
pub fn build_opml(folders: &[crate::models::Folder], feeds: &[crate::models::Feed]) -> String {
    use quick_xml::escape::escape;

    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <opml version=\"2.0\">\n  \
           <head>\n    <title>rssterm subscriptions</title>\n  </head>\n  <body>\n",
    );

    let feed_line = |feed: &crate::models::Feed, indent: &str| -> String {
        let title = escape(&feed.title);
        let xml_url = escape(&feed.feed_url);
        let html = feed
            .site_url
            .as_deref()
            .map(|u| format!(" htmlUrl=\"{}\"", escape(u)))
            .unwrap_or_default();
        format!(
            "{indent}<outline type=\"rss\" text=\"{title}\" title=\"{title}\" xmlUrl=\"{xml_url}\"{html}/>\n"
        )
    };

    for folder in folders {
        let name = escape(&folder.name);
        out.push_str(&format!("    <outline text=\"{name}\" title=\"{name}\">\n"));
        for feed in feeds.iter().filter(|f| f.folder_id == Some(folder.id)) {
            out.push_str(&feed_line(feed, "      "));
        }
        out.push_str("    </outline>\n");
    }

    // Uncategorized feeds sit at the top level, which is where other readers
    // expect them.
    for feed in feeds.iter().filter(|f| f.folder_id.is_none()) {
        out.push_str(&feed_line(feed, "    "));
    }

    out.push_str("  </body>\n</opml>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
    <opml version="2.0">
      <head><title>subscriptions</title></head>
      <body>
        <outline text="dev" title="dev">
          <outline type="rss" text="hacker news" title="hacker news"
                   xmlUrl="https://hn.example/rss" htmlUrl="https://hn.example/"/>
          <outline type="rss" text="lobsters" xmlUrl="https://lobste.rs/rss"/>
        </outline>
        <outline type="rss" text="loose feed" xmlUrl="https://loose.example/feed"/>
      </body>
    </opml>"#;

    #[test]
    fn parses_folders_and_feeds() {
        let feeds = parse_opml(SAMPLE).unwrap();
        assert_eq!(feeds.len(), 3);

        assert_eq!(
            feeds[0],
            OpmlFeed {
                folder: Some("dev".into()),
                title: "hacker news".into(),
                xml_url: "https://hn.example/rss".into(),
                html_url: Some("https://hn.example/".into()),
            }
        );
        assert_eq!(feeds[1].folder.as_deref(), Some("dev"));
        assert_eq!(
            feeds[1].title, "lobsters",
            "falls back to the text attribute"
        );
        assert_eq!(feeds[2].folder, None, "a top-level feed has no folder");
    }

    #[test]
    fn a_folder_outline_is_not_mistaken_for_a_feed() {
        let feeds = parse_opml(SAMPLE).unwrap();
        assert!(
            !feeds.iter().any(|f| f.title == "dev"),
            "outlines without xmlUrl are folders, not feeds"
        );
    }

    #[test]
    fn deep_nesting_is_flattened_to_the_outermost_folder() {
        let xml = r#"<opml version="2.0"><body>
            <outline text="tech">
              <outline text="rust">
                <outline type="rss" text="this week in rust" xmlUrl="https://twir.example/rss"/>
              </outline>
            </outline>
        </body></opml>"#;
        let feeds = parse_opml(xml).unwrap();
        assert_eq!(feeds[0].folder.as_deref(), Some("tech"));
    }

    #[test]
    fn tolerates_lowercase_attribute_names() {
        let xml = r#"<opml version="2.0"><body>
            <outline type="rss" text="odd" xmlurl="https://odd.example/rss" htmlurl="https://odd.example/"/>
        </body></opml>"#;
        let feeds = parse_opml(xml).unwrap();
        assert_eq!(feeds[0].xml_url, "https://odd.example/rss");
        assert_eq!(feeds[0].html_url.as_deref(), Some("https://odd.example/"));
    }

    #[test]
    fn unescapes_entities_in_titles() {
        let xml = r#"<opml version="2.0"><body>
            <outline type="rss" text="Ben &amp; Jerry&apos;s" xmlUrl="https://bj.example/rss"/>
        </body></opml>"#;
        let feeds = parse_opml(xml).unwrap();
        assert_eq!(feeds[0].title, "Ben & Jerry's");
    }

    #[test]
    fn rejects_a_document_that_is_not_opml() {
        assert!(matches!(
            parse_opml("<html><body>nope</body></html>"),
            Err(AppError::Parse(_))
        ));
    }

    #[test]
    fn export_round_trips_through_import() {
        use crate::models::{Feed, Folder};

        let folders = vec![Folder {
            id: 1,
            name: "dev".into(),
            collapsed: false,
            sort_order: 0,
            unread_count: 0,
        }];
        let feeds = vec![
            Feed {
                id: 1,
                folder_id: Some(1),
                title: "hacker news".into(),
                feed_url: "https://hn.example/rss".into(),
                site_url: Some("https://hn.example/".into()),
                last_synced_at: None,
                last_error: None,
                sort_order: 0,
                unread_count: 0,
                fetch_full_content: false,
            },
            Feed {
                id: 2,
                folder_id: None,
                title: "loose & wild".into(),
                feed_url: "https://loose.example/feed?a=1&b=2".into(),
                site_url: None,
                last_synced_at: None,
                last_error: None,
                sort_order: 1,
                unread_count: 0,
                fetch_full_content: false,
            },
        ];

        let xml = build_opml(&folders, &feeds);
        let parsed = parse_opml(&xml).unwrap();

        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].folder.as_deref(), Some("dev"));
        assert_eq!(parsed[0].xml_url, "https://hn.example/rss");
        // Ampersands in titles and query strings must survive the round trip.
        assert_eq!(parsed[1].title, "loose & wild");
        assert_eq!(parsed[1].xml_url, "https://loose.example/feed?a=1&b=2");
        assert_eq!(parsed[1].folder, None);
    }
}
