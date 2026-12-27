//! An offline sample library for evaluating the native reader.

use std::sync::Arc;

use rss_core::db::{Db, repo};

pub fn database() -> rss_core::error::Result<Arc<Db>> {
    let db = Arc::new(Db::open_in_memory()?);
    db.with(|conn| {
        let tx = conn.unchecked_transaction()?;
        let engineering = repo::create_folder(&tx, "Engineering")?;
        let design = repo::create_folder(&tx, "Design")?;
        let feeds = [
            ("Systems Notebook", "https://systems.example/feed.xml", Some(engineering)),
            ("Compiler Dispatch", "https://compiler.example/feed.xml", Some(engineering)),
            ("Field Notes", "https://design.example/feed.xml", Some(design)),
            ("The Long Read", "https://longread.example/feed.xml", None),
        ];
        let mut ids = Vec::new();
        for (title, url, folder) in feeds {
            let id = repo::insert_feed(&tx, title, url, None, folder)?;
            repo::mark_feed_synced(&tx, id, None, None)?;
            ids.push(id);
        }
        let stories = [
            (2, "Designing calm interfaces", "Mira Chen"),
            (1, "What a cleaner compiler error can teach us", "Leo Park"),
            (0, "Indexing a lifetime of reading", "Sam Rivera"),
            (3, "A quiet morning on the Coast Starlight", "Sophie Bell"),
            (2, "Drawing diagrams that read well on paper", "Mira Chen"),
            (0, "A small guide to SQLite write-ahead logs", "Sam Rivera"),
            (1, "A release checklist for weekend projects", "Leo Park"),
            (3, "How the library kept its card catalogue", "Sophie Bell"),
            (0, "Measuring latency on a cold start", "Sam Rivera"),
            (2, "Designing keyboard hints people remember", "Mira Chen"),
            (1, "Mapping the paths through a Rust program", "Leo Park"),
            (3, "The sound of an empty station", "Sophie Bell"),
        ];
        for (i, (feed, title, author)) in stories.into_iter().enumerate() {
            let body = if i == 0 {
                ARTICLE.to_owned()
            } else {
                format!("<p>{title} starts with a question: what should we keep, and what can we leave behind?</p><p>These notes collect examples from the workbench and a few experiments worth trying again.</p>")
            };
            repo::upsert_article(&tx, ids[feed], &repo::IncomingArticle {
                guid: format!("demo-{i}"),
                title: title.into(),
                author: Some(author.into()),
                url: Some(format!("https://example.org/notes/{i}")),
                published_at: Some(repo::now() - 1_080 - (i as i64 * 1_320)),
                content_html: Some(body),
                summary: None,
            })?;
        }
        repo::set_read(&tx, &[4, 6, 10], true)?;
        repo::toggle_star(&tx, 2)?;
        repo::toggle_star(&tx, 5)?;
        repo::toggle_saved(&tx, 8)?;
        tx.commit()?;
        Ok(())
    })?;
    Ok(db)
}

const ARTICLE: &str = r#"
<p>A good reader gives articles a place to land. When I open mine in the morning, I want to see what arrived, pick a story, and settle into reading.</p>
<p>That sounds straightforward until you lay out the screen. Every label competes for a little attention. A useful test is to hide each one in turn and see whether the next step gets harder to find.</p>
<h2>Give the next action one place</h2>
<p>The article list keeps its title, feed, and age in the same columns. I can scan down the feed column while my hand rests on <code>j</code> and <code>k</code>. Opening a story leaves the list and my position beside it.</p>
<blockquote><p>Leave enough room around the thing someone came to read.</p></blockquote>
<h2>Make the offline case ordinary</h2>
<p>Download the text when the feed syncs and write it to SQLite. The train can slip into a tunnel halfway through a paragraph and the next page still opens. Until the next connection, the reader shows when it last checked the feed.</p>
<ul><li>Keep the source link beside the title.</li><li>Use the same shortcuts in a narrow window.</li><li>Save articles with one keystroke.</li></ul>
<p>These are small decisions. Their value is how little I have to think about them the next morning.</p>
"#;
