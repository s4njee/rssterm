//! The window (plan-gpui.md §6.2): the sidebar flush on the canvas, and the content panel with
//! the toolbar, the article table, the reader and the status bar.

use std::ops::Range;

use blackbird::scale::px;
use blackbird::theme::Palette;
use blackbird::widgets::{icon, inset_bar, tip};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, div, prelude::*, uniform_list,
};
use rss_core::models::{ArticleListItem, Feed, Filter};

use crate::format;
use crate::keys::{self, *};
use crate::model::{AppModel, SelectionMoved};
use crate::theme;

/// Design sizes (§6.2).
const SIDEBAR: f32 = 232.;
const BAR: f32 = 48.;
/// The content panel's margin, and with its border where its contents start.
const MARGIN: f32 = 6.;
const INSET: f32 = MARGIN + 1.;
const LIST: f32 = 540.;
const ROW: f32 = 28.;
const SIDE_ROW: f32 = 26.;
const FEED_COLUMN: f32 = 120.;
const AGE_COLUMN: f32 = 54.;
/// Room for the Mac's close, minimise and zoom buttons at the top left.
const LIGHTS: f32 = if cfg!(target_os = "macos") { 76. } else { 0. };

/// Where macOS draws its window buttons: level with the toolbar's middle.
pub fn traffic_lights() -> gpui::Point<gpui::Pixels> {
    gpui::point(gpui::px(16.), gpui::px((INSET + BAR / 2. - 7.).round()))
}

static STAND_INS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Draw stand-ins for the Mac's window buttons, which an offscreen window (a screenshot)
/// doesn't get from the system.
pub fn draw_stand_ins(on: bool) {
    STAND_INS.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn stand_ins() -> impl IntoElement {
    let at = traffic_lights();
    div()
        .absolute()
        .left(at.x)
        .top(at.y)
        .flex()
        .gap(gpui::px(8.))
        .children([0xff5f57, 0xfebc2e, 0x28c840].map(|colour| {
            div()
                .size(gpui::px(12.))
                .rounded_full()
                .bg(gpui::rgb(colour))
        }))
}

/// The feed badges' colours, picked by feed id (the mockup's set).
const BADGES: [u32; 8] = [
    0xff6600, 0xe6e6e6, 0xac130d, 0xf2cf76, 0xe85c33, 0xe5127d, 0xff4e00, 0x7aa7d6,
];

pub struct Workspace {
    model: Entity<AppModel>,
    focus: FocusHandle,
    list: UniformListScrollHandle,
    sidebar_visible: bool,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let list = UniformListScrollHandle::new();
        let subscriptions = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe(&model, |this, _, moved: &SelectionMoved, cx| {
                this.list.scroll_to_item(moved.0, ScrollStrategy::Nearest);
                cx.notify();
            }),
        ];
        Self {
            model,
            focus,
            list,
            sidebar_visible: true,
            _subscriptions: subscriptions,
        }
    }

    pub fn model(&self) -> &Entity<AppModel> {
        &self.model
    }

    fn update_model(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut AppModel, &mut Context<AppModel>),
    ) {
        self.model.update(cx, f);
    }

    fn open_original(&mut self, cx: &mut Context<Self>) {
        let url = self
            .model
            .read(cx)
            .article
            .as_ref()
            .and_then(|a| a.url.clone());
        if let Some(url) = url {
            cx.open_url(&url);
        }
    }

    /* ---------------- sidebar ---------------- */

    fn sidebar(&self, p: Palette, m: &AppModel, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut rows: Vec<AnyElement> = Vec::new();
        let all = m.filter == Filter::All;

        rows.push(section("Views", p).into_any_element());
        rows.push(
            self.view_row(
                "all",
                "inbox",
                "All feeds",
                Some(m.summary.total),
                Filter::All,
                false,
            )
            .current(all && !m.unread_only)
            .render(p, cx),
        );
        rows.push(
            self.view_row("unread", "dot", "Unread", None, Filter::All, true)
                .current(all && m.unread_only)
                .render(p, cx),
        );
        rows.push(
            self.view_row(
                "starred",
                "star",
                "Starred",
                None,
                Filter::Starred,
                m.unread_only,
            )
            .count_plain(m.summary.starred)
            .current(m.filter == Filter::Starred)
            .render(p, cx),
        );
        rows.push(
            self.view_row(
                "saved",
                "bookmark",
                "Read later",
                None,
                Filter::Saved,
                m.unread_only,
            )
            .count_plain(m.summary.saved)
            .current(m.filter == Filter::Saved)
            .render(p, cx),
        );

        if !m.folders.is_empty() {
            rows.push(section("Folders", p).into_any_element());
        } else if !m.feeds.is_empty() {
            rows.push(section("Feeds", p).into_any_element());
        }
        for folder in &m.folders {
            let id = folder.id;
            let collapsed = folder.collapsed;
            let current = m.filter == (Filter::Folder { id });
            let chevron = div()
                .id(("chevron", id as u64))
                .flex_none()
                .child(icon(
                    if collapsed { "right" } else { "down" },
                    12.,
                    p.text_faint,
                ))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.update_model(cx, |m, cx| m.set_folder_collapsed(id, !collapsed, cx));
                }));
            rows.push(
                side_row(("folder", id as u64), p, current)
                    .child(chevron)
                    .child(icon("folder", 16., p.text_muted).ml(px(-4.)))
                    .child(label(folder.name.clone()))
                    .child(count(folder.unread_count, true, p))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.update_model(cx, |m, cx| m.set_filter(Filter::Folder { id }, cx));
                    }))
                    .into_any_element(),
            );
            if !collapsed {
                for feed in m.feeds.iter().filter(|f| f.folder_id == Some(id)) {
                    rows.push(self.feed_row(feed, true, m, p, cx));
                }
            }
        }
        for feed in m.feeds.iter().filter(|f| f.folder_id.is_none()) {
            rows.push(self.feed_row(feed, false, m, p, cx));
        }

        rows.push(section("Sync", p).into_any_element());
        rows.push(self.sync_section(p, m).into_any_element());

        div()
            .w(px(SIDEBAR))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .px(px(8.))
            .bg(p.bg_sidebar)
            .child(
                // Level with the toolbar, which sits inside the panel's margin.
                window_bar(div().id("sidebar-bar"))
                    .mt(px(INSET))
                    .h(px(BAR))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(4.))
                    .pl(px(LIGHTS))
                    .child(
                        icon_button("hide-sidebar", "sidebar", p).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.sidebar_visible = false;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(12.))
                    .children(rows),
            )
    }

    fn view_row(
        &self,
        id: &'static str,
        glyph: &'static str,
        name: &'static str,
        unread: Option<i64>,
        filter: Filter,
        unread_only: bool,
    ) -> ViewRow {
        ViewRow {
            id,
            glyph,
            name,
            count: unread.map(|n| (n, true)),
            filter,
            unread_only,
            current: false,
        }
    }

    fn feed_row(
        &self,
        feed: &Feed,
        indented: bool,
        m: &AppModel,
        p: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let id = feed.id;
        let current = m.filter == (Filter::Feed { id });
        let initial: SharedString = feed
            .title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
            .into();
        let colour = BADGES[id.rem_euclid(BADGES.len() as i64) as usize];
        side_row(("feed", id as u64), p, current)
            .when(indented, |d| d.pl(px(30.)))
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .rounded(px(4.))
                    .bg(gpui::rgb(colour))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(0x111111))
                    .child(initial),
            )
            .child(label(feed.title.clone()))
            .when_some(feed.last_error.clone(), |d, error| {
                d.child(tip(
                    error,
                    div()
                        .id(("feed-error", id as u64))
                        .size(px(6.))
                        .flex_none()
                        .rounded_full()
                        .bg(p.status_error),
                ))
            })
            .child(count(feed.unread_count, true, p))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.update_model(cx, |m, cx| m.set_filter(Filter::Feed { id }, cx));
            }))
            .into_any_element()
    }

    fn sync_section(&self, p: Palette, m: &AppModel) -> impl IntoElement + use<> {
        let feeds = m.feeds.len();
        let failing = m.failing();
        let now = format::now();
        let share = if m.sync.running && feeds > 0 {
            (m.sync.reported as f32 / feeds as f32).clamp(0.02, 1.)
        } else {
            1.
        };
        let line = if m.sync.running {
            format!("syncing {} of {feeds}", m.sync.reported.min(feeds))
        } else {
            let synced = format::synced(m.sync.last, now);
            match (m.sync.interval, m.sync.last) {
                (None, _) => format!("{synced} · manual"),
                (Some(every), Some(last)) => match last + every - now {
                    // The scheduler looks once a minute.
                    due if due <= 60 => format!("{synced} · due"),
                    due => format!("{synced} · next {}", format::relative(Some(0), due)),
                },
                (Some(_), None) => synced,
            }
        };
        div()
            .flex()
            .flex_col()
            .child(
                side_row("sync-row", p, false)
                    .child(icon("sync", 16., p.text_muted))
                    .child(label(format!(
                        "{feeds} feed{}",
                        if feeds == 1 { "" } else { "s" }
                    )))
                    .when(failing > 0, |d| {
                        d.child(
                            div()
                                .font_family(p.mono)
                                .text_size(px(11.5))
                                .text_color(p.status_error)
                                .child(format!("{failing} failing")),
                        )
                    }),
            )
            .child(
                div()
                    .pl(px(32.))
                    .pr(px(8.))
                    .pt(px(2.))
                    .child(
                        div()
                            .mt(px(6.))
                            .h(px(3.))
                            .rounded(px(9.))
                            .bg(p.bg_track)
                            .overflow_hidden()
                            .child(div().h_full().w(gpui::relative(share)).rounded(px(9.)).bg(
                                if m.sync.running {
                                    p.accent
                                } else {
                                    p.text_muted
                                },
                            )),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .font_family(p.mono)
                            .text_size(px(11.5))
                            .text_color(p.text_faint)
                            .child(line),
                    ),
            )
    }

    /* ---------------- toolbar ---------------- */

    fn toolbar(&self, p: Palette, m: &AppModel, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut crumbs: Vec<AnyElement> = vec![crumb("home", "All feeds".into(), false, p)];
        let mut push = |glyph: &'static str, name: SharedString, last: bool| {
            crumbs.push(div().text_color(p.text_ghost).child("/").into_any_element());
            crumbs.push(crumb(glyph, name, last, p));
        };
        match m.filter {
            Filter::All if m.unread_only => push("dot", "Unread".into(), true),
            Filter::All => {}
            Filter::Starred => push("star", "Starred".into(), true),
            Filter::Saved => push("bookmark", "Read later".into(), true),
            Filter::Folder { id } => {
                if let Some(folder) = m.folder(id) {
                    push("folder", folder.name.clone().into(), true);
                }
            }
            Filter::Feed { id } => {
                if let Some(feed) = m.feed(id) {
                    if let Some(folder) = feed.folder_id.and_then(|f| m.folder(f)) {
                        push("folder", folder.name.clone().into(), false);
                    }
                    push("rss", feed.title.clone().into(), true);
                }
            }
        }
        let at_top = m.filter == Filter::All;

        window_bar(div().id("toolbar"))
            .h(px(BAR))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(10.))
            .border_b_1()
            .border_color(p.border_subtle)
            .when(!self.sidebar_visible, |d| {
                d.pl(px(LIGHTS.max(10.)))
                    .child(
                        icon_button("show-sidebar", "sidebar", p).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.sidebar_visible = true;
                                cx.notify();
                            },
                        )),
                    )
            })
            .child(
                icon_button("up", "up", p)
                    .when(at_top, |d| d.text_color(p.text_ghost))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_model(cx, |m, cx| m.go_up(cx));
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .ml(px(10.))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .text_color(p.text_muted)
                    .children(crumbs),
            )
            .child(div().flex_1())
            .when(m.unread_only, |d| d.child(chip("unread only", p)))
            .child(
                div()
                    .id("refresh")
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .ml(px(6.))
                    .rounded(px(p.radius_control))
                    .text_color(p.text_secondary)
                    .font_weight(FontWeight::MEDIUM)
                    .hover(|s| s.bg(p.bg_control))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon("refresh", 16., p.text_secondary))
                    .child(if m.sync.running {
                        "Syncing…"
                    } else {
                        "Refresh"
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_model(cx, |m, cx| m.refresh_all(cx));
                    })),
            )
    }

    /* ---------------- article table ---------------- */

    fn table(
        &self,
        p: Palette,
        m: &AppModel,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = self.focus.is_focused(window);
        let header = div()
            .h(px(ROW))
            .flex_none()
            .flex()
            .items_center()
            .pl(px(32.))
            .pr(px(14.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text_secondary)
            .border_b_1()
            .border_color(p.border_subtle)
            .child(div().flex_1().child("Title ▾"))
            .child(div().w(px(FEED_COLUMN)).pl(px(12.)).child("Feed"))
            .child(div().w(px(AGE_COLUMN)).flex().justify_end().child("Age"));

        let body: AnyElement = if m.rows.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.text_faint)
                .child(if !m.loaded {
                    "Loading…"
                } else if m.unread_only {
                    "Nothing unread here."
                } else {
                    "Nothing here yet."
                })
                .into_any_element()
        } else {
            uniform_list(
                "articles",
                m.rows.len(),
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    let m = this.model.read(cx);
                    let now = format::now();
                    let rows: Vec<_> = range
                        .map(|ix| (ix, m.rows[ix].clone(), m.selected == Some(ix)))
                        .collect();
                    rows.into_iter()
                        .map(|(ix, row, selected)| {
                            article_row(ix, &row, selected, focused, now, p).on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    window.focus(&this.focus, cx);
                                    this.update_model(cx, |m, cx| m.select(ix, cx));
                                },
                            ))
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.list)
            .flex_1()
            .pt(px(4.))
            .into_any_element()
        };

        div()
            .w(px(LIST))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .min_w_0()
            .border_r_1()
            .border_color(p.border_subtle)
            .child(header)
            .child(body)
    }

    /* ---------------- reader (the full one is G3) ---------------- */

    fn reader(&self, p: Palette, m: &AppModel) -> impl IntoElement + use<> {
        let now = format::now();
        let content: AnyElement = match &m.article {
            None => div()
                .pt(px(120.))
                .flex()
                .justify_center()
                .text_color(p.text_faint)
                .child(if m.rows.is_empty() {
                    ""
                } else {
                    "Press j to open the first article."
                })
                .into_any_element(),
            Some(a) => {
                let path = match &a.folder_name {
                    Some(folder) => format!("{folder} / {}", a.feed_title),
                    None => a.feed_title.clone(),
                };
                let when = format::relative(a.published_at, now);
                let meta = match &a.author {
                    Some(author) if !author.trim().is_empty() => format!("{author} · {when} ago"),
                    _ => format!("{when} ago"),
                };
                let flags = [
                    (a.is_starred, "★ starred", p.status_warn),
                    (a.is_saved, "↓ saved", p.rate_up),
                ];
                div()
                    .max_w(px(700.))
                    .w_full()
                    .mx_auto()
                    .px(px(48.))
                    .pt(px(36.))
                    .pb(px(80.))
                    .child(
                        div()
                            .font_family(p.mono)
                            .text_size(px(11.5))
                            .text_color(p.text_faint)
                            .child(path),
                    )
                    .child(
                        div()
                            .mt(px(12.))
                            .mb(px(10.))
                            .text_size(px(26.))
                            .line_height(px(32.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(a.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .font_family(p.mono)
                            .text_size(px(12.))
                            .text_color(p.text_muted)
                            .child(meta)
                            .children(
                                flags
                                    .into_iter()
                                    .filter(|f| f.0)
                                    .map(|(_, text, colour)| div().text_color(colour).child(text)),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(28.))
                            .text_size(px(15.))
                            .line_height(px(25.5))
                            .text_color(p.text_faint)
                            .child(
                                "The reader arrives in G3. Press o to open the original in \
                                 your browser.",
                            ),
                    )
                    .into_any_element()
            }
        };
        div()
            .id("reader")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(content)
    }

    /* ---------------- status bar ---------------- */

    fn status_bar(&self, p: Palette, m: &AppModel) -> impl IntoElement + use<> {
        let place: Vec<(String, bool)> = match m.filter {
            Filter::All if m.unread_only => vec![("Unread".into(), true)],
            Filter::All => vec![("All feeds".into(), true)],
            Filter::Starred => vec![("Starred".into(), true)],
            Filter::Saved => vec![("Read later".into(), true)],
            Filter::Folder { id } => vec![(
                m.folder(id).map(|f| f.name.clone()).unwrap_or_default(),
                true,
            )],
            Filter::Feed { id } => {
                let feed = m.feed(id);
                let folder = feed
                    .and_then(|f| f.folder_id)
                    .and_then(|id| m.folder(id))
                    .map(|f| (f.name.clone(), false));
                folder
                    .into_iter()
                    .chain(feed.map(|f| (f.title.clone(), true)))
                    .collect()
            }
        };
        let position = m.selected.map_or(0, |ix| ix + 1);
        let counts = format!(
            "{} of {} · {} unread · {}",
            format::count(position as i64),
            format::count(m.rows.len() as i64),
            format::count(m.summary.total),
            format::synced(m.sync.last, format::now()),
        );
        let hints = [
            (&["j", "k"][..], "move"),
            (&["o"], "open"),
            (&["s"], "star"),
            (&["m"], "read"),
            (&["u"], "unread"),
        ];
        div()
            .h(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .border_t_1()
            .border_color(p.border_subtle)
            .text_size(px(12.))
            .text_color(p.text_muted)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(
                div()
                    .font_family(p.mono)
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .px(px(7.))
                    .py(px(1.))
                    .rounded(px(p.radius_chip))
                    .bg(p.accent_tint)
                    .text_color(p.accent_text)
                    .child("NORMAL"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .text_color(p.text_faint)
                    .child("/")
                    .children(place.into_iter().flat_map(|(name, last)| {
                        [
                            div().child("›").into_any_element(),
                            div()
                                .when(last, |d| {
                                    d.text_color(p.text_secondary)
                                        .font_weight(FontWeight::MEDIUM)
                                })
                                .child(name)
                                .into_any_element(),
                        ]
                    })),
            )
            .when_some(m.error.clone(), |d, error| {
                d.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(p.status_error)
                        .child(error),
                )
            })
            .child(div().flex_1())
            .child(counts)
            .child(div().flex().gap(px(12.)).text_color(p.text_faint).children(
                hints.into_iter().map(|(keys, what)| {
                    div()
                        .flex()
                        .gap(px(4.))
                        .items_center()
                        .children(keys.iter().map(|k| kbd(k, p)))
                        .child(what)
                }),
            ))
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = blackbird::theme::palette(cx);
        let model = self.model.clone();
        let m = model.read(cx);
        let sidebar = self.sidebar_visible.then(|| self.sidebar(p, m, cx));
        let toolbar = self.toolbar(p, m, cx);
        let table = self.table(p, m, window, cx);
        let reader = self.reader(p, m);
        let status = self.status_bar(p, m);

        let root = div()
            .id("workspace")
            .key_context(keys::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.update_model(cx, |m, cx| m.move_by(1, cx))
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.update_model(cx, |m, cx| m.move_by(-1, cx))
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| {
                this.update_model(cx, |m, cx| m.select_first(cx))
            }))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                this.update_model(cx, |m, cx| m.select_last(cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleUnreadOnly, _, cx| {
                this.update_model(cx, |m, cx| m.toggle_unread_only(cx))
            }))
            .on_action(cx.listener(|this, _: &RefreshAll, _, cx| {
                this.update_model(cx, |m, cx| m.refresh_all(cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleRead, _, cx| {
                this.update_model(cx, |m, cx| m.toggle_read(cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleStar, _, cx| {
                this.update_model(cx, |m, cx| m.toggle_star(cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleSaved, _, cx| {
                this.update_model(cx, |m, cx| m.toggle_saved(cx))
            }))
            .on_action(
                cx.listener(|this, _: &GoUp, _, cx| this.update_model(cx, |m, cx| m.go_up(cx))),
            )
            .on_action(cx.listener(|this, _: &OpenOriginal, _, cx| this.open_original(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.sidebar_visible = !this.sidebar_visible;
                cx.notify();
            }))
            .relative()
            .size_full()
            .flex()
            .bg(p.bg_canvas)
            .text_color(p.text_secondary)
            .font_family(p.font)
            .text_size(px(13.))
            .line_height(px(18.))
            .children(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .m(px(MARGIN))
                    .when(self.sidebar_visible, |d| d.ml_0())
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_window)
                    .rounded(px(p.radius_panel))
                    .shadow(vec![blackbird::theme::box_shadow(p.shadow_window)])
                    .child(toolbar)
                    .child(div().flex_1().min_h_0().flex().child(table).child(reader))
                    .child(status),
            )
            .when(
                self.sidebar_visible && STAND_INS.load(std::sync::atomic::Ordering::Relaxed),
                |d| d.child(stand_ins()),
            );
        blackbird::csd::decorate(
            root.into_any_element(),
            blackbird::csd::Frame::of(&p),
            window,
            cx,
        )
    }
}

/* ---------------- pieces ---------------- */

struct ViewRow {
    id: &'static str,
    glyph: &'static str,
    name: &'static str,
    count: Option<(i64, bool)>,
    filter: Filter,
    unread_only: bool,
    current: bool,
}

impl ViewRow {
    fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    fn count_plain(mut self, n: i64) -> Self {
        self.count = Some((n, false));
        self
    }

    fn render(self, p: Palette, cx: &Context<Workspace>) -> AnyElement {
        let (filter, unread_only) = (self.filter, self.unread_only);
        side_row(self.id, p, self.current)
            .child(icon(self.glyph, 16., p.text_muted))
            .child(label(self.name))
            .children(self.count.map(|(n, hot)| count(n, hot, p)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.update_model(cx, |m, cx| m.set_view(filter, unread_only, cx));
            }))
            .into_any_element()
    }
}

fn section(name: &'static str, p: Palette) -> impl IntoElement {
    div()
        .pt(px(14.))
        .pb(px(6.))
        .px(px(8.))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text_primary)
        .child(name)
}

fn side_row(
    id: impl Into<gpui::ElementId>,
    p: Palette,
    current: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(SIDE_ROW))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .rounded(px(p.radius_control))
        .whitespace_nowrap()
        .text_color(p.text_secondary)
        .when(current, |d| {
            d.bg(p.bg_control_active).text_color(p.text_primary)
        })
        .when(!current, |d| d.hover(|s| s.bg(p.bg_control)))
}

fn label(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into())
}

/// An unread count: OpenMono, in the accent when it is unread and not zero.
fn count(n: i64, unread: bool, p: Palette) -> impl IntoElement {
    div()
        .flex_none()
        .font_family(p.mono)
        .text_size(px(11.5))
        .text_color(if unread && n > 0 {
            p.accent_text
        } else {
            p.text_faint
        })
        .child(if n > 0 {
            format::count(n)
        } else {
            String::new()
        })
}

fn crumb(glyph: &'static str, name: SharedString, last: bool, p: Palette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .min_w_0()
        .child(icon(glyph, 16., p.text_muted))
        .child(
            div()
                .overflow_hidden()
                .text_ellipsis()
                .when(last, |d| {
                    d.text_color(p.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .child(name),
        )
        .into_any_element()
}

fn chip(text: &'static str, p: Palette) -> impl IntoElement {
    div()
        .font_family(p.mono)
        .text_size(px(11.))
        .px(px(7.))
        .py(px(1.))
        .rounded(px(p.radius_chip))
        .bg(p.accent_tint)
        .text_color(p.accent_text)
        .child(text)
}

fn kbd(key: &str, p: Palette) -> impl IntoElement {
    div()
        .font_family(p.mono)
        .text_size(px(10.5))
        .line_height(px(15.))
        .min_w(px(16.))
        .px(px(4.))
        .flex()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_b_2()
        .border_color(p.border_default)
        .bg(p.bg_control)
        .text_color(p.text_muted)
        .child(key.to_string())
}

fn icon_button(id: &'static str, glyph: &'static str, p: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(p.radius_control))
        .text_color(p.text_muted)
        .hover(|s| s.bg(p.bg_control).text_color(p.text_primary))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon(glyph, 16., p.text_muted))
}

/// A bar the window moves by: a press drags it, a double click zooms.
fn window_bar(bar: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    bar.on_mouse_down(MouseButton::Left, |e: &MouseDownEvent, window, _| {
        if e.click_count == 2 {
            if cfg!(target_os = "macos") {
                window.titlebar_double_click();
            } else {
                window.zoom_window();
            }
        } else {
            window.start_window_move();
        }
    })
}

fn article_row(
    ix: usize,
    row: &ArticleListItem,
    selected: bool,
    focused: bool,
    now: i64,
    p: Palette,
) -> gpui::Stateful<gpui::Div> {
    let read = row.is_read;
    div().id(("article", ix)).h(px(ROW)).px(px(6.)).child(
        div()
            .size_full()
            .flex()
            .items_center()
            .pl(px(6.))
            .pr(px(8.))
            .rounded(px(p.radius_chip))
            .whitespace_nowrap()
            .when(selected, |d| {
                d.bg(if focused {
                    theme::focused_tint(&p)
                } else {
                    p.accent_tint
                })
                .shadow(vec![inset_bar(p.accent)])
            })
            .when(!selected, |d| d.hover(|s| s.bg(p.bg_row_alt)))
            .child(
                div().w(px(20.)).flex_none().child(
                    div()
                        .size(px(7.))
                        .ml(px(6.))
                        .rounded_full()
                        .when(!read, |d| d.bg(p.accent)),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(if read { p.text_faint } else { p.text_primary })
                    .font_weight(if read {
                        FontWeight::NORMAL
                    } else {
                        FontWeight::MEDIUM
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(row.title.clone()),
                    )
                    .when(row.is_starred, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .text_color(p.status_warn)
                                .child("★"),
                        )
                    })
                    .when(row.is_saved, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(px(11.))
                                .text_color(p.rate_up)
                                .child("↓"),
                        )
                    }),
            )
            .child(
                div()
                    .w(px(FEED_COLUMN))
                    .flex_none()
                    .pl(px(12.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(p.text_muted)
                    .child(row.feed_title.clone()),
            )
            .child(
                div()
                    .w(px(AGE_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .font_family(p.mono)
                    .text_size(px(11.5))
                    .text_color(p.text_faint)
                    .child(format::relative(row.published_at, now)),
            ),
    )
}
