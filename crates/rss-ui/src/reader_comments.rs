//! The native Hacker News thread displayed under an article.

use rss_core::sync::hn::{HnComment, HnCommentsResponse};
use rss_html::Doc;

pub(crate) enum Comments {
    Idle,
    Loading,
    Unavailable,
    Ready(Thread),
}

pub(crate) struct Thread {
    pub total: u64,
    pub url: String,
    pub comments: Vec<Comment>,
}

pub(crate) struct Comment {
    pub id: usize,
    pub author: String,
    pub time: String,
    pub doc: Doc,
    pub replies: usize,
    pub children: Vec<Comment>,
}

impl From<HnCommentsResponse> for Thread {
    fn from(response: HnCommentsResponse) -> Self {
        let mut next = 0;
        Self {
            total: response.total,
            url: response.hn_url,
            comments: response
                .comments
                .into_iter()
                .map(|comment| Comment::parse(comment, &mut next))
                .collect(),
        }
    }
}

impl Comment {
    fn parse(comment: HnComment, next: &mut usize) -> Self {
        let id = *next;
        *next += 1;
        Self {
            id,
            author: comment.author,
            time: comment.time_ago,
            doc: rss_html::parse(&comment.text_html),
            replies: comment.reply_count,
            children: comment
                .children
                .into_iter()
                .map(|child| Self::parse(child, next))
                .collect(),
        }
    }
}
