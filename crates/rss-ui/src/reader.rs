//! The native article reader and its text selection.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use blackbird::scale::px;
use blackbird::theme::Palette;
use gpui::{
    Action, AnyElement, App, ClipboardItem, Context, Entity, FocusHandle, FontStyle, FontWeight,
    HighlightStyle, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement, Pixels, Point, Render, ScrollHandle,
    SharedString, SharedUri, StatefulInteractiveElement, StrikethroughStyle, Styled, StyledImage,
    StyledText, TextLayout, UnderlineStyle, WeakEntity, Window, canvas, div, img,
    prelude::FluentBuilder as _, relative,
};
use rss_core::{models::ArticleFull, sync::hn};
use rss_html::{Block, Doc, Inlines, Style};
use unicode_segmentation::UnicodeSegmentation;
use url::Url;

use crate::{
    format,
    keys::*,
    model::AppModel,
    reader_comments::{Comment, Comments, Thread},
};

pub(crate) fn open_link(href: &str, cx: &mut App) {
    if Url::parse(href).is_ok_and(|url| matches!(url.scheme(), "https" | "http" | "mailto")) {
        cx.open_url(href);
    }
}

/// A place in the text: which unit, and a byte index into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pos {
    unit: usize,
    ix: usize,
}

struct Unit {
    text: String,
    layout: TextLayout,
    links: Vec<(Range<usize>, String)>,
}

pub struct Reader {
    model: Entity<AppModel>,
    article_id: Option<i64>,
    html: String,
    doc: Doc,
    anchor: Option<Pos>,
    head: Option<Pos>,
    dragging: bool,
    drag_pointer: Option<Point<Pixels>>,
    _drag_scroll: Option<gpui::Task<()>>,
    over_link: bool,
    units: Rc<RefCell<Vec<Unit>>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    visible_images: HashSet<String>,
    hn_id: Option<u64>,
    comments: Comments,
    collapsed: HashSet<usize>,
    comments_task: Option<gpui::Task<()>>,
    _model_observer: gpui::Subscription,
}

impl Reader {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&model, |_, _, cx| cx.notify());
        Self {
            model,
            article_id: None,
            html: String::new(),
            doc: Doc::default(),
            anchor: None,
            head: None,
            dragging: false,
            drag_pointer: None,
            _drag_scroll: None,
            over_link: false,
            units: Rc::default(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            visible_images: HashSet::new(),
            hn_id: None,
            comments: Comments::Idle,
            collapsed: HashSet::new(),
            comments_task: None,
            _model_observer: observer,
        }
    }

    pub fn page(&self, direction: f32, cx: &mut Context<Self>) {
        let offset = self.scroll.offset();
        let height = self.scroll.bounds().size.height;
        let next = (offset.y + height * direction * 0.9).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(gpui::point(offset.x, next));
        cx.notify();
    }

    fn update_document(&mut self, id: Option<i64>, html: &str) {
        if self.article_id != id {
            self.article_id = id;
            self.visible_images.clear();
            self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        } else if self.html == html {
            return;
        }
        self.anchor = None;
        self.head = None;
        self.stop_drag();
        self.html = html.to_owned();
        self.doc = rss_html::parse(html);
    }

    fn load_comments(&mut self, item: Option<u64>, cx: &mut Context<Self>) {
        if self.hn_id == item {
            return;
        }
        self.hn_id = item;
        self.collapsed.clear();
        self.comments_task = None;
        self.comments = Comments::Idle;
        let (Some(id), Some(syncer)) = (item, self.model.read(cx).syncer()) else {
            return;
        };
        self.comments = Comments::Loading;
        self.comments_task = Some(cx.spawn(async move |this, cx| {
            // Navigation can pass many HN rows before the reader settles.
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let (send, receive) = async_channel::bounded(1);
            syncer.runtime().spawn(async move {
                let response = tokio::select! {
                    response = hn::fetch_comments(id) => response,
                    _ = send.closed() => return,
                };
                let _ = send.send(response.map(Thread::from)).await;
            });
            let response = receive.recv().await.ok().flatten();
            this.update(cx, |reader, cx| {
                if reader.hn_id == Some(id) {
                    reader.comments = response.map_or(Comments::Unavailable, Comments::Ready);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn toggle_replies(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&id) {
            self.collapsed.insert(id);
        }
        self.anchor = None;
        self.head = None;
        cx.notify();
    }

    fn start_selection(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(pos) = self.hit(event.position) else {
            self.anchor = None;
            self.head = None;
            self.stop_drag();
            cx.notify();
            return;
        };
        let selection = {
            let units = self.units.borrow();
            let unit = &units[pos.unit];
            match event.click_count {
                2 => word_at(&unit.text, pos.ix),
                3.. => {
                    let bounds = unit.layout.bounds();
                    let index_at = |x| match unit
                        .layout
                        .index_for_position(gpui::point(x, event.position.y))
                    {
                        Ok(ix) | Err(ix) => ix.min(unit.text.len()),
                    };
                    index_at(bounds.left())..index_at(bounds.right())
                }
                _ => pos.ix..pos.ix,
            }
        };
        if !event.modifiers.shift || self.anchor.is_none() {
            self.anchor = Some(Pos {
                unit: pos.unit,
                ix: selection.start,
            });
        }
        self.head = Some(Pos {
            unit: pos.unit,
            ix: selection.end,
        });
        self.dragging = true;
        self.drag_pointer = Some(event.position);
        cx.notify();
    }

    fn stop_drag(&mut self) {
        self.dragging = false;
        self.drag_pointer = None;
        self._drag_scroll = None;
    }

    fn drag_step(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pointer) = self.drag_pointer else {
            return false;
        };
        let bounds = self.scroll.bounds();
        let top = bounds.top() + px(18.);
        let bottom = bounds.bottom() - px(18.);
        let speed = if pointer.y < top {
            (top - pointer.y).min(px(28.))
        } else if pointer.y > bottom {
            -(pointer.y - bottom).min(px(28.))
        } else {
            return false;
        };
        let offset = self.scroll.offset();
        let next = (offset.y + speed).clamp(-self.scroll.max_offset().y, px(0.));
        if next == offset.y {
            return false;
        }
        let target = gpui::point(
            pointer.x,
            pointer.y.clamp(bounds.top(), bounds.bottom()) + next - offset.y,
        );
        if let Some(pos) = self.hit(target) {
            self.head = Some(pos);
        }
        self.scroll.set_offset(gpui::point(offset.x, next));
        cx.notify();
        true
    }

    fn watch_drag(&mut self, cx: &mut Context<Self>) {
        if self._drag_scroll.is_some() || !self.drag_step(cx) {
            return;
        }
        self._drag_scroll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let keep_scrolling = this
                    .update(cx, |reader, cx| reader.drag_step(cx))
                    .unwrap_or(false);
                if !keep_scrolling {
                    this.update(cx, |reader, _| {
                        if let Some(task) = reader._drag_scroll.take() {
                            task.detach();
                        }
                    })
                    .ok();
                    break;
                }
            }
        }));
    }

    fn ordered(&self) -> Option<(Pos, Pos)> {
        let (a, h) = (self.anchor?, self.head?);
        (a != h).then(|| if a <= h { (a, h) } else { (h, a) })
    }

    /// The pointer's place in the text: the unit it is over, or the nearest one below it.
    fn hit(&self, point: Point<Pixels>) -> Option<Pos> {
        let units = self.units.borrow();
        if let Some((unit, text)) = units
            .iter()
            .enumerate()
            .find(|(_, unit)| unit.layout.bounds().contains(&point))
        {
            let ix = match text.layout.index_for_position(point) {
                Ok(ix) | Err(ix) => ix.min(text.text.len()),
            };
            return Some(Pos { unit, ix });
        }
        for (i, unit) in units.iter().enumerate() {
            let b = unit.layout.bounds();
            if point.y <= b.bottom() {
                if point.y < b.top() {
                    return Some(Pos { unit: i, ix: 0 });
                }
                let ix = match unit.layout.index_for_position(point) {
                    Ok(ix) | Err(ix) => ix.min(unit.text.len()),
                };
                return Some(Pos { unit: i, ix });
            }
        }
        units.last().map(|u| Pos {
            unit: units.len() - 1,
            ix: u.text.len(),
        })
    }

    /// The link under the pointer, if it is over a link's glyphs.
    fn link_at(&self, point: Point<Pixels>) -> Option<String> {
        let units = self.units.borrow();
        let unit = units.iter().find(|u| u.layout.bounds().contains(&point))?;
        let ix = unit.layout.index_for_position(point).ok()?;
        unit.links
            .iter()
            .find(|(r, _)| r.contains(&ix))
            .map(|(_, href)| href.clone())
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.ordered()?;
        let units = self.units.borrow();
        let mut parts = Vec::new();
        for (i, unit) in units.iter().enumerate().take(end.unit + 1).skip(start.unit) {
            let from = if i == start.unit {
                start.ix.min(unit.text.len())
            } else {
                0
            };
            let to = if i == end.unit {
                end.ix.min(unit.text.len())
            } else {
                unit.text.len()
            };
            if from < to {
                parts.push(&unit.text[from..to]);
            }
        }
        Some(parts.join("\n"))
    }

    fn copy(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text().filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn copy_link(&self, cx: &mut App) {
        if let Some(url) = self
            .model
            .read(cx)
            .article
            .as_ref()
            .and_then(|a| a.url.clone())
        {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
        }
    }

    pub fn copy_text(&self, cx: &mut App) {
        let model = self.model.read(cx);
        let Some(article) = &model.article else {
            return;
        };
        let html = article.body_html().unwrap_or("");
        let text = if self.article_id == Some(article.id) && self.html == html {
            self.doc.plain_text()
        } else {
            rss_html::parse(html).plain_text()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn select_all(&mut self, _: &SelectReaderText, _: &mut Window, cx: &mut Context<Self>) {
        let units = self.units.borrow();
        if let Some(last) = units.last() {
            self.anchor = Some(Pos { unit: 0, ix: 0 });
            self.head = Some(Pos {
                unit: units.len() - 1,
                ix: last.text.len(),
            });
        }
        drop(units);
        cx.notify();
    }
}

fn word_at(text: &str, index: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .find_map(|(start, word)| {
            let end = start + word.len();
            (start <= index && index < end).then_some(start..end)
        })
        .unwrap_or(index..index)
}

/// What the block builders need from the pane.
struct Paint<'a> {
    p: Palette,
    units: &'a RefCell<Vec<Unit>>,
    selection: Option<(Pos, Pos)>,
    next_image: Cell<usize>,
    visible_images: &'a HashSet<String>,
    reader: WeakEntity<Reader>,
    article_id: Option<i64>,
}

impl Paint<'_> {
    /// The selected byte range of the unit about to be drawn.
    fn selected(&self, unit: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.selection?;
        if unit < start.unit || unit > end.unit {
            return None;
        }
        let from = if unit == start.unit { start.ix } else { 0 };
        let to = if unit == end.unit { end.ix } else { len };
        (from < to).then_some(from..to)
    }

    /// One text unit: styled, clickable where it links, highlighted where selected.
    fn text(&self, inl: &Inlines, mono: bool) -> AnyElement {
        let id = self.units.borrow().len();
        let selected = self.selected(id, inl.text.len());
        let (runs, families) = runs(inl, selected, &self.p);
        let mut styled = StyledText::new(inl.text.clone()).with_highlights(runs);
        if !mono && !families.is_empty() {
            styled = styled.with_font_family_overrides(families);
        }
        let links = inl
            .spans
            .iter()
            .filter_map(|s| match &s.style {
                Style::Link(href) => Some((s.range.clone(), href.clone())),
                _ => None,
            })
            .collect();
        self.units.borrow_mut().push(Unit {
            text: inl.text.clone(),
            layout: styled.layout().clone(),
            links,
        });
        styled.into_any_element()
    }

    fn comment(&self, comment: &Comment, collapsed: &HashSet<usize>) -> AnyElement {
        let p = self.p;
        let id = comment.id;
        let closed = collapsed.contains(&id);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .font_family(p.mono)
                    .text_size(px(12.))
                    .text_color(p.text_secondary)
                    .child(comment.author.clone())
                    .child(div().text_color(p.text_faint).child(comment.time.clone())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .text_size(px(14.))
                    .line_height(relative(1.6))
                    .children(self.blocks(&comment.doc.blocks)),
            )
            .when(!comment.children.is_empty(), |d| {
                let reader = self.reader.clone();
                let keyboard_reader = reader.clone();
                let toggle = div()
                    .id(("comment-replies", id))
                    .tab_index(0)
                    .key_context(COMMENT_REPLIES_CONTEXT)
                    .role(gpui::accesskit::Role::Button)
                    .aria_label(format!("Replies to {}", comment.author))
                    .aria_expanded(!closed)
                    .min_w(px(16.))
                    .flex_none()
                    .cursor_pointer()
                    .border_l_2()
                    .border_color(p.border_default)
                    .hover(|d| d.border_color(p.accent))
                    .focus(|d| d.border_color(p.accent))
                    .on_action(move |_: &ToggleCommentReplies, _, cx| {
                        keyboard_reader
                            .update(cx, |r, cx| r.toggle_replies(id, cx))
                            .ok();
                    })
                    .on_click(move |_, _, cx| {
                        reader.update(cx, |r, cx| r.toggle_replies(id, cx)).ok();
                    });
                if closed {
                    d.child(
                        toggle
                            .pl(px(6.))
                            .text_size(px(12.))
                            .text_color(p.accent_text)
                            .child(format!(
                                "[+{}]",
                                comment.replies.max(comment.children.len())
                            )),
                    )
                } else {
                    d.child(
                        div().flex().child(toggle).child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(12.))
                                .children(
                                    comment.children.iter().map(|c| self.comment(c, collapsed)),
                                ),
                        ),
                    )
                }
            })
            .into_any_element()
    }

    fn thread(&self, item: u64, comments: &Comments, collapsed: &HashSet<usize>) -> AnyElement {
        let p = self.p;
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .pt(px(18.))
            .border_t_1()
            .border_color(p.border_subtle);
        let label = match comments {
            Comments::Ready(thread) => {
                let name = if thread.total == 1 {
                    "comment"
                } else {
                    "comments"
                };
                format!("{} {name}", thread.total)
            }
            _ => "Hacker News".to_owned(),
        };
        let url = match comments {
            Comments::Ready(thread) => thread.url.clone(),
            _ => format!("https://news.ycombinator.com/item?id={item}"),
        };
        section = section.child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(label),
                )
                .child(
                    div()
                        .id("hn-original")
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(p.accent_text)
                        .child("View on HN ↗")
                        .on_click(move |_, _, cx| open_link(&url, cx)),
                ),
        );
        match comments {
            Comments::Idle => {}
            Comments::Loading => {
                section = section.child(div().text_color(p.text_faint).child("Loading comments…"))
            }
            Comments::Unavailable => {
                section = section.child(
                    div()
                        .text_color(p.text_faint)
                        .child("Comments unavailable."),
                )
            }
            Comments::Ready(thread) => {
                section =
                    section.children(thread.comments.iter().map(|c| self.comment(c, collapsed)))
            }
        }
        section.into_any_element()
    }

    fn blocks(&self, blocks: &[Block]) -> Vec<AnyElement> {
        blocks.iter().map(|b| self.block(b)).collect()
    }

    fn block(&self, block: &Block) -> AnyElement {
        let p = &self.p;
        match block {
            Block::Heading { level, text } => {
                let size = match level {
                    1 => 22.,
                    2 => 19.,
                    3 => 17.,
                    _ => 15.,
                };
                div()
                    .mt(px(14.))
                    .text_size(px(size))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .child(self.text(text, false))
                    .into_any_element()
            }
            Block::Para(text) => div().child(self.text(text, false)).into_any_element(),
            Block::Quote(blocks) => div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .pl(px(18.))
                .border_l_2()
                .border_color(p.accent)
                .text_color(p.text_secondary)
                .children(self.blocks(blocks))
                .into_any_element(),
            Block::Code { text } => div()
                .p(px(12.))
                .rounded(px(p.radius_card))
                .bg(p.bg_control)
                .font_family(p.mono)
                .text_size(px(13.))
                .line_height(relative(1.5))
                .text_color(p.text_primary)
                .child(self.text(
                    &Inlines {
                        text: text.clone(),
                        spans: Vec::new(),
                    },
                    true,
                ))
                .into_any_element(),
            Block::List {
                ordered,
                start,
                items,
            } => div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(items.iter().enumerate().map(|(i, item)| {
                    let marker = if *ordered {
                        format!("{}.", *start as usize + i)
                    } else {
                        "•".to_string()
                    };
                    div()
                        .flex()
                        .child(
                            div()
                                .w(px(24.))
                                .flex_none()
                                .text_color(p.text_faint)
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .flex_1()
                                .min_w_0()
                                .children(self.blocks(item)),
                        )
                }))
                .into_any_element(),
            Block::Image { src, alt, link } => {
                if !Url::parse(src).is_ok_and(|url| url.scheme() == "https") {
                    return div().child(alt.clone()).into_any_element();
                }
                let fallback = if alt.is_empty() {
                    "Image unavailable".to_owned()
                } else {
                    alt.clone()
                };
                let faint = p.text_faint;
                let index = self.next_image.get();
                self.next_image.set(index + 1);
                let picture = if self.visible_images.contains(src) {
                    img(SharedUri::from(src.clone()))
                        .max_w_full()
                        .max_h(px(360.))
                        .object_fit(ObjectFit::ScaleDown)
                        .rounded(px(p.radius_card))
                        .with_fallback(move || {
                            div()
                                .text_size(px(12.))
                                .text_color(faint)
                                .child(fallback.clone())
                                .into_any_element()
                        })
                        .with_loading(|| div().h(px(100.)).into_any_element())
                        .into_any_element()
                } else {
                    let reader = self.reader.clone();
                    let src = src.clone();
                    let article_id = self.article_id;
                    canvas(
                        move |bounds, window, cx| {
                            if bounds.intersects(&window.content_mask().bounds) {
                                window.defer(cx, move |_, cx| {
                                    reader
                                        .update(cx, |reader, cx| {
                                            if reader.article_id == article_id
                                                && reader.visible_images.insert(src)
                                            {
                                                cx.notify();
                                            }
                                        })
                                        .ok();
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .w_full()
                    .h(px(100.))
                    .into_any_element()
                };
                div()
                    .id(("article-image", index))
                    .flex()
                    .justify_center()
                    .when_some(link.clone(), |d, href| {
                        d.cursor_pointer()
                            .on_click(move |_, _, cx| open_link(&href, cx))
                    })
                    .child(picture)
                    .into_any_element()
            }
            Block::Rule => div()
                .h(px(1.))
                .my(px(8.))
                .bg(p.border_subtle)
                .into_any_element(),
            Block::Table { header, rows } => {
                let row = |cells: &Vec<Inlines>, head: bool| {
                    div().flex().children(cells.iter().map(|cell| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(8.))
                            .py(px(5.))
                            .border_b_1()
                            .border_color(p.border_subtle)
                            .when(head, |d| {
                                d.font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                            })
                            .child(self.text(cell, false))
                    }))
                };
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .line_height(relative(1.45))
                    .children(header.iter().map(|h| row(h, true)))
                    .children(rows.iter().map(|r| row(r, false)))
                    .into_any_element()
            }
        }
    }
}

type Highlights = Vec<(Range<usize>, HighlightStyle)>;
type FontFamilies = Vec<(Range<usize>, SharedString)>;

/// `inl`'s spans and the selection as sorted, non-overlapping highlight runs (what
/// `StyledText::with_highlights` needs), and the code ranges for the mono font override.
fn runs(inl: &Inlines, selected: Option<Range<usize>>, p: &Palette) -> (Highlights, FontFamilies) {
    let mut cuts = vec![0, inl.text.len()];
    for s in &inl.spans {
        cuts.extend([s.range.start, s.range.end]);
    }
    if let Some(r) = &selected {
        cuts.extend([r.start, r.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    let mut families = Vec::new();
    for w in cuts.windows(2) {
        let seg = w[0]..w[1];
        if seg.is_empty() {
            continue;
        }
        let mut h = HighlightStyle::default();
        let mut any = false;
        let mut is_code = false;
        for s in inl
            .spans
            .iter()
            .filter(|s| s.range.start <= seg.start && s.range.end >= seg.end)
        {
            any = true;
            match &s.style {
                Style::Em => h.font_style = Some(FontStyle::Italic),
                Style::Strong => h.font_weight = Some(FontWeight::SEMIBOLD),
                Style::Code => {
                    is_code = true;
                    h.background_color = Some(p.bg_control.into());
                    h.color = Some(p.text_primary.into());
                }
                Style::Strike => {
                    h.strikethrough = Some(StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    })
                }
                Style::Sup | Style::Sub => h.fade_out = Some(0.2),
                Style::Link(_) => {
                    h.color = Some(p.accent_text.into());
                    h.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(Hsla::from(p.accent_text).opacity(0.45)),
                        wavy: false,
                    });
                }
            }
        }
        if selected
            .as_ref()
            .is_some_and(|r| r.start <= seg.start && r.end >= seg.end)
        {
            any = true;
            h.background_color = Some(Hsla::from(p.accent).opacity(0.35));
        }
        if is_code {
            families.push((seg.clone(), p.mono.into()));
        } else if h.font_style == Some(FontStyle::Italic) && p.font == blackbird::fonts::INTER {
            families.push((seg.clone(), "Inter".into()));
        }
        if any {
            out.push((seg, h));
        }
    }
    (out, families)
}

fn action_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    action: impl Action + Clone + 'static,
    p: Palette,
) -> impl IntoElement {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(9.))
        .py(px(4.))
        .rounded(px(p.radius_control))
        .bg(if active { p.accent_tint } else { p.bg_control })
        .border_1()
        .border_color(p.border_control)
        .text_size(px(12.))
        .line_height(px(18.))
        .hover(|d| d.bg(p.bg_control_active))
        .child(label)
        .on_click(move |_, window, cx| window.dispatch_action(Box::new(action.clone()), cx))
}

fn header(article: &ArticleFull, p: Palette) -> impl IntoElement {
    let path = match &article.folder_name {
        Some(folder) => format!("{folder} / {}", article.feed_title),
        None => article.feed_title.clone(),
    };
    let age = match format::relative(article.published_at, format::now()).as_str() {
        "—" => None,
        "now" => Some("just now".to_owned()),
        age => Some(format!("{age} ago")),
    };
    let meta = article
        .author
        .iter()
        .filter(|a| !a.trim().is_empty())
        .cloned()
        .chain(age)
        .collect::<Vec<_>>()
        .join(" · ");
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .font_family(p.mono)
                .text_size(px(11.5))
                .text_color(p.text_faint)
                .child(path),
        )
        .child(
            div()
                .text_size(px(26.))
                .line_height(relative(1.25))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child(article.title.clone()),
        )
        .when(!meta.is_empty(), |d| {
            d.child(
                div()
                    .font_family(p.mono)
                    .text_size(px(12.))
                    .text_color(p.text_muted)
                    .child(meta),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .child(action_button(
                    "star",
                    if article.is_starred {
                        "★ Starred (s)"
                    } else {
                        "☆ Star (s)"
                    },
                    article.is_starred,
                    ToggleStar,
                    p,
                ))
                .child(action_button(
                    "save",
                    if article.is_saved {
                        "Saved (d)"
                    } else {
                        "Read later (d)"
                    },
                    article.is_saved,
                    ToggleSaved,
                    p,
                ))
                .child(action_button(
                    "read",
                    if article.is_read {
                        "Mark unread (m)"
                    } else {
                        "Mark read (m)"
                    },
                    false,
                    ToggleRead,
                    p,
                ))
                .when(article.web_url().is_some(), |d| {
                    d.child(action_button(
                        "original",
                        "Open ↗ (o)",
                        false,
                        OpenOriginal,
                        p,
                    ))
                }),
        )
}

impl Render for Reader {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = blackbird::theme::palette(cx);
        let model = self.model.clone();
        let state = model.read(cx);
        let article = state.article.as_ref();
        self.update_document(
            article.map(|a| a.id),
            article.and_then(ArticleFull::body_html).unwrap_or(""),
        );
        let hn_id = article
            .and_then(|a| a.content_html.as_deref().or(a.summary.as_deref()))
            .and_then(hn::extract_hn_item_id);
        self.load_comments(hn_id, cx);
        let state = model.read(cx);
        let article = state.article.as_ref();
        self.units.borrow_mut().clear();
        let paint = Paint {
            p,
            units: &self.units,
            selection: self.ordered(),
            next_image: Cell::new(0),
            visible_images: &self.visible_images,
            reader: cx.entity().downgrade(),
            article_id: self.article_id,
        };
        let content = if let Some(a) = article {
            div()
                .max_w(px(700.))
                .w_full()
                .mx_auto()
                .px(px(36.))
                .pt(px(36.))
                .pb(px(80.))
                .flex()
                .flex_col()
                .gap(px(18.))
                .text_size(px(15.))
                .line_height(relative(1.7))
                .child(header(a, p))
                .when(self.doc.blocks.is_empty() && hn_id.is_none(), |d| {
                    d.child(
                        div()
                            .text_color(p.text_faint)
                            .child("This feed provides no article text."),
                    )
                })
                .children(paint.blocks(&self.doc.blocks))
                .when_some(hn_id, |d, item| {
                    d.child(paint.thread(item, &self.comments, &self.collapsed))
                })
        } else {
            div()
                .pt(px(100.))
                .flex()
                .justify_center()
                .text_color(p.text_faint)
                .child(if state.selected.is_some() {
                    "Loading article…"
                } else if state.rows.is_empty() {
                    ""
                } else {
                    "Press j to open the first article."
                })
        };
        div()
            .id("reader")
            .key_context("Reader")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::select_all))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .text_color(p.text_body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.start_selection(e, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let over_link = this.link_at(e.position).is_some();
                if e.pressed_button != Some(MouseButton::Left) {
                    this.stop_drag();
                } else if this.dragging {
                    this.drag_pointer = Some(e.position);
                    if let Some(pos) = this.hit(e.position)
                        && Some(pos) != this.head
                    {
                        this.head = Some(pos);
                        cx.notify();
                    }
                    this.watch_drag(cx);
                }
                if over_link != this.over_link {
                    this.over_link = over_link;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    if this.dragging
                        && e.click_count == 1
                        && this.anchor == this.head
                        && this.anchor == this.hit(e.position)
                        && let Some(href) = this.link_at(e.position)
                    {
                        open_link(&href, cx);
                    }
                    this.stop_drag();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.stop_drag();
                }),
            )
            .when(self.over_link, |d| d.cursor_pointer())
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AppContext as _;

    #[gpui::test]
    fn enter_toggles_a_focused_comment_thread(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let db = crate::demo::database().unwrap();
        db.with(|conn| {
            conn.execute(
                "UPDATE articles SET content_html = ?1 WHERE id = 1",
                [r#"<p>Article body.</p><a href="https://news.ycombinator.com/item?id=42">Discussion</a>"#],
            )?;
            Ok(())
        }).unwrap();
        let model = cx.new(|cx| AppModel::new(db, None, None, cx));
        let (reader, window) = cx.add_window_view(|_, cx| Reader::new(model.clone(), cx));
        window.run_until_parked();
        model.update(window, |model, cx| model.select(0, cx));
        window.run_until_parked();
        reader.update(window, |reader, cx| {
            assert_eq!(reader.hn_id, Some(42));
            reader.comments = Comments::Ready(Thread {
                total: 2,
                url: "https://news.ycombinator.com/item?id=42".into(),
                comments: vec![Comment {
                    id: 0,
                    author: "reader".into(),
                    time: "now".into(),
                    doc: rss_html::parse("Parent comment"),
                    replies: 1,
                    children: vec![Comment {
                        id: 1,
                        author: "reply".into(),
                        time: "now".into(),
                        doc: rss_html::parse("Child comment"),
                        replies: 0,
                        children: Vec::new(),
                    }],
                }],
            });
            cx.notify();
        });
        window.run_until_parked();
        window.update(|window, cx| window.focus_next(cx));
        window.simulate_keystrokes("enter");
        assert!(reader.read_with(window, |reader, _| reader.collapsed.contains(&0)));
        window.simulate_keystrokes("enter");
        assert!(!reader.read_with(window, |reader, _| reader.collapsed.contains(&0)));
    }
}
