//! Sanitized feed HTML → a small block model the reader draws natively (plan-gpui.md §5.1).
//!
//! The input is what rssterm stores: publisher HTML already cleaned by ammonia at ingest. Anything this module doesn't know keeps its text and is counted in
//! [`Doc::fallbacks`], so nothing a feed says is silently dropped.
//!
//! Inline text is flattened into one string per block with styled byte ranges ([`Inlines`]),
//! which is the shape GPUI's `StyledText` takes.

use std::collections::BTreeMap;
use std::ops::Range;

use ego_tree::NodeRef;
use scraper::{Html, Node};

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        text: Inlines,
    },
    Para(Inlines),
    Quote(Vec<Block>),
    Code {
        text: String,
    },
    List {
        ordered: bool,
        start: u32,
        items: Vec<Vec<Block>>,
    },
    Image {
        src: String,
        alt: String,
        link: Option<String>,
    },
    Rule,
    Table {
        header: Option<Vec<Inlines>>,
        rows: Vec<Vec<Inlines>>,
    },
}

/// Text with styled byte ranges. Ranges may nest (a link inside bold); the renderer splits
/// them into runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inlines {
    pub text: String,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Style {
    Em,
    Strong,
    Code,
    Strike,
    Sup,
    Sub,
    Link(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub blocks: Vec<Block>,
    /// Elements this module doesn't model, by tag: their text was kept, their shape wasn't.
    pub fallbacks: BTreeMap<String, usize>,
}

impl Doc {
    /// Every word the reader shows, in order (for fidelity checks and `Y` "copy text").
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            block_text(block, &mut out);
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn block_text(block: &Block, out: &mut String) {
    let mut push = |s: &str| {
        out.push_str(s);
        out.push(' ');
    };
    match block {
        Block::Heading { text, .. } | Block::Para(text) => push(&text.text),
        Block::Code { text } => push(text),
        Block::Quote(blocks) => blocks.iter().for_each(|b| block_text(b, out)),
        Block::List { items, .. } => items.iter().flatten().for_each(|b| block_text(b, out)),
        Block::Table { header, rows } => {
            for cell in header.iter().flatten().chain(rows.iter().flatten()) {
                push(&cell.text);
            }
        }
        Block::Image { .. } | Block::Rule => {}
    }
}

/// Parse sanitized HTML (a fragment, as stored) into blocks.
pub fn parse(html: &str) -> Doc {
    let fragment = Html::parse_fragment(html);
    let mut b = Builder::default();
    b.children(fragment.tree.root());
    let blocks = b.finish();
    Doc {
        blocks,
        fallbacks: b.fallbacks,
    }
}

#[derive(Default)]
struct Builder {
    out: Vec<Block>,
    inline: Inlines,
    open: Vec<(usize, Style)>,
    pending_space: bool,
    heading: Option<u8>,
    links: Vec<String>,
    fallbacks: BTreeMap<String, usize>,
}

impl Builder {
    fn finish(&mut self) -> Vec<Block> {
        self.flush();
        std::mem::take(&mut self.out)
    }

    /// A child builder for a quote or list item, sharing the fallback counts.
    fn nested(&mut self, node: NodeRef<Node>) -> Vec<Block> {
        let mut child = Builder {
            links: self.links.clone(),
            ..Builder::default()
        };
        child.children(node);
        let blocks = child.finish();
        for (tag, n) in child.fallbacks {
            *self.fallbacks.entry(tag).or_default() += n;
        }
        blocks
    }

    /// Ends the paragraph (or heading) being collected.
    fn flush(&mut self) {
        // Close spans still open at a block boundary (`<b>a<p>b</p></b>`): they end here.
        let end = self.inline.text.trim_end().len();
        for (start, style) in self.open.drain(..) {
            if start < end {
                self.inline.spans.push(Span {
                    range: start..end,
                    style,
                });
            }
        }
        let mut inline = std::mem::take(&mut self.inline);
        self.pending_space = false;
        let trimmed = inline.text.trim_end().len();
        inline.text.truncate(trimmed);
        for span in &mut inline.spans {
            span.range.end = span.range.end.min(trimmed);
        }
        inline.spans.retain(|s| s.range.start < s.range.end);
        if inline.text.trim().is_empty() {
            return;
        }
        match self.heading {
            Some(level) => self.out.push(Block::Heading {
                level,
                text: inline,
            }),
            None => self.out.push(Block::Para(inline)),
        }
    }

    fn block(&mut self, block: Block) {
        self.flush();
        self.out.push(block);
    }

    fn text(&mut self, text: &str) {
        for ch in text.chars() {
            if ch.is_whitespace() {
                if !self.inline.text.is_empty() && !self.inline.text.ends_with('\n') {
                    self.pending_space = true;
                }
            } else {
                if self.pending_space {
                    self.inline.text.push(' ');
                    self.pending_space = false;
                }
                self.inline.text.push(ch);
            }
        }
    }

    fn open(&mut self, style: Style) {
        if self.pending_space {
            self.inline.text.push(' ');
            self.pending_space = false;
        }
        self.open.push((self.inline.text.len(), style));
    }

    fn close(&mut self) {
        if let Some((start, style)) = self.open.pop() {
            let end = self.inline.text.len();
            if start < end {
                self.inline.spans.push(Span {
                    range: start..end,
                    style,
                });
            }
        }
    }

    fn styled(&mut self, style: Style, node: NodeRef<Node>) {
        let depth = self.open.len();
        self.open(style);
        self.children(node);
        // A block inside the span may have flushed it already.
        if self.open.len() > depth {
            self.close();
        }
    }

    fn children(&mut self, node: NodeRef<Node>) {
        for child in node.children() {
            self.node(child);
        }
    }

    fn node(&mut self, node: NodeRef<Node>) {
        match node.value() {
            Node::Text(text) => self.text(text),
            Node::Element(el) => self.element(el.name(), node),
            Node::Fragment | Node::Document => self.children(node),
            _ => {}
        }
    }

    fn element(&mut self, name: &str, node: NodeRef<Node>) {
        let el = node.value().as_element().expect("element");
        match name {
            "html" | "body" => self.children(node),
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "aside"
            | "figure" | "details" | "summary" | "center" | "nav" | "address" | "dl" | "dd"
            | "hgroup" | "li" => {
                self.flush();
                self.children(node);
                self.flush();
            }
            "dt" => {
                self.flush();
                self.styled(Style::Strong, node);
                self.flush();
            }
            "figcaption" => {
                self.flush();
                self.styled(Style::Em, node);
                self.flush();
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                let outer = self.heading.replace(name.as_bytes()[1] - b'0');
                self.children(node);
                self.flush();
                self.heading = outer;
            }
            "blockquote" => {
                let blocks = self.nested(node);
                if !blocks.is_empty() {
                    self.block(Block::Quote(blocks));
                }
            }
            "pre" => {
                let mut text = String::new();
                raw_text(node, &mut text);
                let text = text
                    .trim_end_matches('\n')
                    .trim_start_matches('\n')
                    .to_string();
                if !text.trim().is_empty() {
                    self.block(Block::Code { text });
                }
            }
            "ul" | "ol" => {
                let ordered = name == "ol";
                let start = el.attr("start").and_then(|s| s.parse().ok()).unwrap_or(1);
                let mut items = Vec::new();
                for child in node.children() {
                    let is_li = child.value().as_element().is_some_and(|e| e.name() == "li");
                    if is_li {
                        items.push(self.nested(child));
                    } else if child
                        .value()
                        .as_text()
                        .is_some_and(|t| !t.trim().is_empty())
                        || child.value().is_element()
                    {
                        // Stray content between items: its own item, so it isn't lost.
                        let mut b = Builder::default();
                        b.node(child);
                        let blocks = b.finish();
                        if !blocks.is_empty() {
                            items.push(blocks);
                        }
                    }
                }
                items.retain(|i| !i.is_empty());
                if !items.is_empty() {
                    self.block(Block::List {
                        ordered,
                        start,
                        items,
                    });
                }
            }
            "img" => {
                if let Some(src) = el.attr("src").filter(|s| !s.is_empty()) {
                    self.block(Block::Image {
                        src: src.to_string(),
                        alt: el.attr("alt").unwrap_or_default().to_string(),
                        link: self.links.last().cloned(),
                    });
                }
            }
            "hr" => self.block(Block::Rule),
            "br" => {
                self.pending_space = false;
                if !self.inline.text.is_empty() {
                    self.inline.text.push('\n');
                }
            }
            "table" => self.table(node),
            "em" | "i" | "cite" | "dfn" | "var" => self.styled(Style::Em, node),
            "strong" | "b" => self.styled(Style::Strong, node),
            "code" | "kbd" | "samp" | "tt" => self.styled(Style::Code, node),
            "s" | "del" | "strike" => self.styled(Style::Strike, node),
            "sup" => self.styled(Style::Sup, node),
            "sub" => self.styled(Style::Sub, node),
            "a" => match el.attr("href").filter(|h| !h.is_empty()) {
                Some(href) => {
                    self.links.push(href.to_string());
                    self.styled(Style::Link(href.to_string()), node);
                    self.links.pop();
                }
                None => self.children(node),
            },
            "q" => {
                self.text("“");
                self.children(node);
                self.text("”");
            }
            "span" | "small" | "big" | "u" | "ins" | "mark" | "abbr" | "acronym" | "time"
            | "font" | "label" | "bdi" | "bdo" | "nobr" | "data" | "ruby" | "rb" | "rt" | "rp" => {
                self.children(node)
            }
            "wbr" => {}
            other => {
                *self.fallbacks.entry(other.to_string()).or_default() += 1;
                self.children(node);
            }
        }
    }

    fn table(&mut self, node: NodeRef<Node>) {
        let mut rows: Vec<(bool, Vec<Inlines>)> = Vec::new();
        for tr in node
            .descendants()
            .filter(|n| n.value().as_element().is_some_and(|e| e.name() == "tr"))
        {
            let mut all_th = true;
            let mut cells = Vec::new();
            for cell in tr.children() {
                let Some(el) = cell.value().as_element() else {
                    continue;
                };
                if el.name() != "td" && el.name() != "th" {
                    continue;
                }
                all_th &= el.name() == "th";
                let mut b = Builder::default();
                b.children(cell);
                // A cell is one line of inlines; blocks inside it are joined.
                let mut inl = Inlines::default();
                for block in b.finish() {
                    if let Block::Para(p) | Block::Heading { text: p, .. } = block {
                        if !inl.text.is_empty() {
                            inl.text.push(' ');
                        }
                        let base = inl.text.len();
                        inl.text.push_str(&p.text);
                        inl.spans.extend(p.spans.into_iter().map(|s| Span {
                            range: s.range.start + base..s.range.end + base,
                            style: s.style,
                        }));
                    }
                }
                cells.push(inl);
            }
            if !cells.is_empty() {
                rows.push((all_th, cells));
            }
        }
        if rows.is_empty() {
            return;
        }
        let header = if rows[0].0 {
            Some(rows.remove(0).1)
        } else {
            None
        };
        self.block(Block::Table {
            header,
            rows: rows.into_iter().map(|(_, cells)| cells).collect(),
        });
    }
}

/// Text under `node` exactly as written (for `<pre>`), with `<br>` as a newline.
fn raw_text(node: NodeRef<Node>, out: &mut String) {
    for child in node.children() {
        match child.value() {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) if e.name() == "br" => out.push('\n'),
            Node::Element(_) => raw_text(child, out),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(doc: &Doc, i: usize) -> &Inlines {
        match &doc.blocks[i] {
            Block::Para(p) => p,
            other => panic!("block {i} is {other:?}"),
        }
    }

    #[test]
    fn paragraphs_collapse_whitespace_and_keep_styles() {
        let doc = parse(
            "<p>One  <b>bold\n text</b> and <a href=\"https://x.example/\">a <em>link</em></a>.</p><p>Two</p>",
        );
        assert_eq!(doc.blocks.len(), 2);
        let p = para(&doc, 0);
        assert_eq!(p.text, "One bold text and a link.");
        let style_of = |s: &str| {
            let start = p.text.find(s).unwrap();
            p.spans
                .iter()
                .filter(|sp| sp.range.start <= start && sp.range.end >= start + s.len())
                .map(|sp| sp.style.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(style_of("bold text"), vec![Style::Strong]);
        assert!(style_of("link").contains(&Style::Em));
        assert!(style_of("link").contains(&Style::Link("https://x.example/".into())));
        assert_eq!(&p.text[p.spans[0].range.clone()], "bold text");
    }

    #[test]
    fn bare_text_and_inline_runs_become_a_paragraph() {
        // Lobsters and HN descriptions are bare inline HTML.
        let doc = parse("Comments on <a href=\"https://news.example/1\">this</a>");
        assert_eq!(para(&doc, 0).text, "Comments on this");
    }

    #[test]
    fn blocks_inside_spans_do_not_lose_text() {
        let doc = parse("<b>a<p>b</p>c</b>");
        assert_eq!(doc.plain_text(), "a b c");
    }

    #[test]
    fn headings_quotes_code_lists_rules() {
        let doc = parse(
            "<h2>Title</h2><blockquote><p>q1</p><p>q2</p></blockquote>\
             <pre><code>fn main() {\n    println!();\n}\n</code></pre>\
             <ol start=\"3\"><li>three</li><li><p>four</p><ul><li>nested</li></ul></li></ol><hr>",
        );
        assert!(
            matches!(&doc.blocks[0], Block::Heading { level: 2, text } if text.text == "Title")
        );
        assert!(matches!(&doc.blocks[1], Block::Quote(q) if q.len() == 2));
        assert!(
            matches!(&doc.blocks[2], Block::Code { text } if text == "fn main() {\n    println!();\n}")
        );
        match &doc.blocks[3] {
            Block::List {
                ordered: true,
                start: 3,
                items,
            } => {
                assert_eq!(items.len(), 2);
                assert!(matches!(items[1][1], Block::List { ordered: false, .. }));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(doc.blocks[4], Block::Rule);
    }

    #[test]
    fn images_split_paragraphs_and_remember_their_link() {
        let doc = parse(
            "<p>before <a href=\"https://big.example/\"><img src=\"https://img.example/a.png\" alt=\"A\"></a> after</p>",
        );
        assert_eq!(doc.blocks.len(), 3);
        assert_eq!(
            doc.blocks[1],
            Block::Image {
                src: "https://img.example/a.png".into(),
                alt: "A".into(),
                link: Some("https://big.example/".into())
            }
        );
        assert_eq!(para(&doc, 2).text, "after");
    }

    #[test]
    fn tables_keep_header_and_cells() {
        let doc = parse(
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td><p>2</p><p>x</p></td></tr></tbody></table>",
        );
        match &doc.blocks[0] {
            Block::Table { header, rows } => {
                assert_eq!(header.as_ref().unwrap()[1].text, "b");
                assert_eq!(rows[0][1].text, "2 x");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn br_is_a_line_break_and_unknown_tags_keep_their_text() {
        let doc = parse("<p>one<br>two</p><p><blink>still here</blink></p>");
        assert_eq!(para(&doc, 0).text, "one\ntwo");
        assert_eq!(para(&doc, 1).text, "still here");
        assert_eq!(doc.fallbacks.get("blink"), Some(&1));
    }
}
