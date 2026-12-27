//! The window (plan-gpui.md §6.2): the sidebar flush on the canvas, and the content panel with
//! the toolbar, the article table, the reader and the status bar.

use std::ops::Range;

use blackbird::scale::px;
use blackbird::theme::Palette;
use blackbird::widgets::{icon, inset_bar, tip};
use gpui::{
    AnyElement, AnyWindowHandle, App, ClickEvent, Context, Entity, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Render, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    Subscription, UniformListScrollHandle, Window, div, prelude::*, uniform_list,
};
use mkit::text_field::{InputChanged, TextField};
use rss_core::models::{ArticleListItem, Feed, Filter};

use crate::format;
use crate::keys::{self, *};
use crate::model::{AppModel, SelectionMoved};
use crate::reader::Reader;
use crate::theme;

#[path = "workspace_commands.rs"]
mod commands;
use commands::{Dialog, MenuTarget, Popup};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaneMode {
    Three,
    Two,
    Reader,
}

fn narrow(window: &Window) -> bool {
    window.viewport_size().width < px(900.)
}

pub struct Workspace {
    model: Entity<AppModel>,
    reader: Entity<Reader>,
    window: AnyWindowHandle,
    search_field: Entity<TextField>,
    dialog: Option<Dialog>,
    dialog_focus: FocusHandle,
    next_dialog_id: u64,
    popup: Option<Popup>,
    #[cfg(target_os = "macos")]
    dock_badge: Option<i64>,
    focus: FocusHandle,
    list: UniformListScrollHandle,
    sidebar_visible: bool,
    narrow_reader: bool,
    narrow_folders: bool,
    pane_mode: PaneMode,
    list_width: f32,
    resizing_list: Option<(gpui::Pixels, f32)>,
    _save_bounds: Option<gpui::Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let list = UniformListScrollHandle::new();
        let search_field = cx.new(|cx| TextField::new(cx).with_placeholder("Search articles"));
        let search_focus = search_field.read(cx).focus_handle(cx);
        let subscriptions = vec![
            window.observe_window_appearance(|window, cx| {
                let appearance = *cx.global::<theme::Appearance>();
                if appearance.choice == blackbird::theme::Choice::System {
                    appearance.apply(window.appearance(), cx);
                }
            }),
            cx.subscribe(&search_field, |this, _, InputChanged(text), cx| {
                this.update_model(cx, |m, cx| m.set_search(text.clone(), cx));
            }),
            cx.on_focus_in(&search_focus, window, |_, _, cx| cx.notify()),
            cx.on_focus_out(&search_focus, window, |_, _, _, cx| cx.notify()),
            cx.observe_window_bounds(window, |this, window, cx| {
                let bounds = window.window_bounds();
                let model = this.model.clone();
                this._save_bounds = Some(cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(250))
                        .await;
                    let save = model.update(cx, |m, _| {
                        m.db(move |conn| crate::window_state::save(conn, bounds))
                    });
                    if let Err(error) = save.await {
                        eprintln!("Could not save window bounds: {error}");
                    }
                }));
            }),
            cx.observe(&model, |this, model, cx| {
                #[cfg(target_os = "macos")]
                {
                    let model = model.read(cx);
                    let count = (model.settings.show_dock_badge && model.summary.total > 0)
                        .then_some(model.summary.total);
                    if this.dock_badge != count {
                        this.dock_badge = count;
                        set_dock_badge(count);
                    }
                }
                #[cfg(not(target_os = "macos"))]
                let _ = (this, model);
                cx.notify();
            }),
            cx.subscribe(&model, |this, _, moved: &SelectionMoved, cx| {
                this.list.scroll_to_item(moved.0, ScrollStrategy::Nearest);
                this.narrow_reader = true;
                cx.notify();
            }),
        ];
        let reader = cx.new(|cx| Reader::new(model.clone(), cx));
        Self {
            model,
            reader,
            window: window.window_handle(),
            search_field,
            dialog: None,
            dialog_focus: cx.focus_handle(),
            next_dialog_id: 0,
            popup: None,
            #[cfg(target_os = "macos")]
            dock_badge: None,
            focus,
            list,
            sidebar_visible: true,
            narrow_reader: false,
            narrow_folders: false,
            pane_mode: PaneMode::Three,
            list_width: LIST,
            resizing_list: None,
            _save_bounds: None,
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
            .and_then(|a| a.web_url().map(str::to_owned));
        if let Some(url) = url {
            cx.open_url(&url);
        }
    }

    fn set_pane_mode(&mut self, mode: PaneMode, cx: &mut Context<Self>) {
        self.pane_mode = mode;
        self.sidebar_visible = mode == PaneMode::Three;
        cx.notify();
    }

    fn max_list_width(&self, window: &Window) -> f32 {
        let sidebar = self.sidebar_visible && self.pane_mode == PaneMode::Three;
        let available = blackbird::scale::units(window.viewport_size().width)
            - if sidebar { SIDEBAR } else { 0. };
        (available - 320.).clamp(360., 760.)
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
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                            this.show_menu(MenuTarget::Folder(id), e.position, window, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.narrow_reader = false;
                        this.narrow_folders = false;
                        this.update_model(cx, |m, cx| m.set_filter(Filter::Folder { id }, cx));
                        cx.notify();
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
                        icon_button("add-feed", "plus", p).on_click(
                            cx.listener(|this, _, window, cx| this.add_dialog(window, cx)),
                        ),
                    )
                    .child(
                        icon_button("hide-sidebar", "sidebar", p).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                if narrow(window) {
                                    this.narrow_folders = false;
                                } else {
                                    this.sidebar_visible = false;
                                }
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
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.show_menu(MenuTarget::Feed(id), e.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.narrow_reader = false;
                this.narrow_folders = false;
                this.update_model(cx, |m, cx| m.set_filter(Filter::Feed { id }, cx));
                cx.notify();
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

    fn toolbar(
        &self,
        p: Palette,
        m: &AppModel,
        narrow: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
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
            .when(narrow, |d| d.pl(px((LIGHTS - 44.).max(10.))))
            .when(narrow && self.narrow_reader && m.selected.is_some(), |d| {
                d.child(icon_button("back-to-list", "left", p).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.narrow_reader = false;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    },
                )))
            })
            .when(
                !narrow && (!self.sidebar_visible || self.pane_mode != PaneMode::Three),
                |d| {
                    d.pl(px(LIGHTS.max(10.))).child(
                        icon_button("show-sidebar", "sidebar", p).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.set_pane_mode(PaneMode::Three, cx);
                            },
                        )),
                    )
                },
            )
            .child(
                icon_button("up", "up", p)
                    .when(at_top, |d| d.text_color(p.text_ghost))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.update_model(cx, |m, cx| m.go_up(cx));
                    })),
            )
            .when(!narrow, |d| {
                d.child(
                    icon_button("history-back", "left", p)
                        .when(!m.can_go_back(), |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_model(cx, |m, cx| m.go_back(cx))
                        })),
                )
                .child(
                    icon_button("history-forward", "right", p)
                        .when(!m.can_go_forward(), |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_model(cx, |m, cx| m.go_forward(cx))
                        })),
                )
            })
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
            .when(!narrow, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(2.))
                        .rounded(px(p.radius_control))
                        .bg(p.bg_control)
                        .children(
                            [
                                (PaneMode::Three, "layout-three", "cols3", "Three panes"),
                                (PaneMode::Two, "layout-two", "cols2", "List and reader"),
                                (PaneMode::Reader, "layout-reader", "doc", "Reader only"),
                            ]
                            .into_iter()
                            .map(|(mode, id, glyph, label)| {
                                tip(
                                    label,
                                    icon_button(id, glyph, p)
                                        .when(self.pane_mode == mode, |d| d.bg(p.bg_control_active))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_pane_mode(mode, cx);
                                        })),
                                )
                            }),
                        ),
                )
            })
            .when(!narrow && m.unread_only, |d| {
                d.child(chip("unread only", p))
            })
            .child(
                div()
                    .w(px(190.))
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.search_field.clone()),
            )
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
            .child(icon_button("workspace-menu", "more", p).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.show_menu(MenuTarget::Workspace, e.position, window, cx);
                }),
            ))
    }

    fn narrow_rail(
        &self,
        p: Palette,
        m: &AppModel,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .w(px(44.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(BAR + INSET))
            .gap(px(5.))
            .bg(p.bg_sidebar)
            .child(tip(
                "All feeds",
                icon_button("rail-all", "inbox", p).on_click(cx.listener(|this, _, _, cx| {
                    this.narrow_reader = false;
                    this.narrow_folders = false;
                    this.update_model(cx, |m, cx| m.set_view(Filter::All, false, cx));
                    cx.notify();
                })),
            ))
            .child(
                div()
                    .font_family(p.mono)
                    .text_size(px(10.))
                    .text_color(p.text_faint)
                    .child(format::count(m.summary.total)),
            )
            .child(tip(
                "Starred",
                icon_button("rail-starred", "star", p).on_click(cx.listener(|this, _, _, cx| {
                    this.narrow_reader = false;
                    this.narrow_folders = false;
                    this.update_model(cx, |m, cx| m.set_filter(Filter::Starred, cx));
                    cx.notify();
                })),
            ))
            .child(tip(
                "Read later",
                icon_button("rail-saved", "bookmark", p).on_click(cx.listener(|this, _, _, cx| {
                    this.narrow_reader = false;
                    this.narrow_folders = false;
                    this.update_model(cx, |m, cx| m.set_filter(Filter::Saved, cx));
                    cx.notify();
                })),
            ))
            .child(tip(
                "Feeds and folders",
                icon_button("rail-folders", "folder", p).on_click(cx.listener(|this, _, _, cx| {
                    this.narrow_folders = !this.narrow_folders;
                    cx.notify();
                })),
            ))
    }

    fn divider(&self, p: Palette, width: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("list-divider")
            .w(px(4.))
            .h_full()
            .flex_none()
            .cursor(gpui::CursorStyle::ResizeColumn)
            .bg(p.border_subtle)
            .hover(|d| d.bg(p.accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, _| {
                    this.resizing_list = Some((e.position.x, width));
                }),
            )
    }

    /* ---------------- article table ---------------- */

    fn table(
        &self,
        p: Palette,
        m: &AppModel,
        width: Option<f32>,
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
                } else if !m.search.trim().is_empty() {
                    "No matching articles."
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
                                    this.narrow_reader = true;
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
            .when_some(width, |d, w| d.w(px(w)).flex_none())
            .when(width.is_none(), |d| d.flex_1())
            .h_full()
            .flex()
            .flex_col()
            .min_w_0()
            .child(header)
            .child(body)
    }

    /* ---------------- status bar ---------------- */

    fn status_bar(
        &self,
        p: Palette,
        m: &AppModel,
        inserting: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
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
                    .bg(if inserting {
                        p.bg_control_active
                    } else {
                        p.accent_tint
                    })
                    .text_color(if inserting { p.rate_up } else { p.accent_text })
                    .child(if inserting { "INSERT" } else { "NORMAL" }),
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
            .when_some(m.message.clone().filter(|_| m.error.is_none()), |d, msg| {
                d.child(div().min_w_0().overflow_hidden().text_ellipsis().child(msg))
            })
            .when(m.can_undo_mark(), |d| {
                d.child(
                    div()
                        .id("undo-mark-scope")
                        .px(px(5.))
                        .text_color(p.accent_text)
                        .cursor_pointer()
                        .child("Undo")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_model(cx, |m, cx| m.undo_mark(cx))
                        })),
                )
            })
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
        let compact = narrow(window);
        let desktop_sidebar = !compact && self.sidebar_visible && self.pane_mode == PaneMode::Three;
        let sidebar = if compact {
            Some(self.narrow_rail(p, m, cx).into_any_element())
        } else {
            desktop_sidebar.then(|| self.sidebar(p, m, cx).into_any_element())
        };
        let has_sidebar = sidebar.is_some();
        let show_reader = !compact || (self.narrow_reader && m.selected.is_some());
        let show_table = if compact {
            !show_reader
        } else {
            self.pane_mode != PaneMode::Reader
        };
        let split = show_table && show_reader;
        let toolbar = self.toolbar(p, m, compact, cx);
        let width = self.list_width.clamp(360., self.max_list_width(window));
        let table = show_table.then(|| self.table(p, m, split.then_some(width), window, cx));
        let reader = show_reader.then(|| self.reader.clone());
        let divider = split.then(|| self.divider(p, width, cx));
        let drawer = (compact && self.narrow_folders).then(|| {
            div()
                .id("folder-drawer")
                .absolute()
                .inset_0()
                .left(px(44.))
                .top(px(BAR + INSET))
                .bg(gpui::rgba(0x00000070))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.narrow_folders = false;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .h_full()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.sidebar(p, m, cx)),
                )
        });
        let inserting = self
            .search_field
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let status = self.status_bar(p, m, inserting, cx);
        self.focus_dialog_selection(window, cx);
        let dialog = self.dialog_element(p, window, cx);
        let popup = self.popup.as_mut().map(|popup| {
            if std::mem::take(&mut popup.focus_on_render) {
                let menu = popup.view.downgrade();
                window.defer(cx, move |window, cx| {
                    if let Some(menu) = menu.upgrade() {
                        let focus = menu.read(cx).focus_handle(cx);
                        window.focus(&focus, cx);
                    }
                });
            }
            popup.view.clone()
        });
        let context = if self.dialog.is_some() || self.popup.is_some() {
            keys::DIALOG_CONTEXT
        } else if inserting {
            keys::INPUT_CONTEXT
        } else {
            keys::CONTEXT
        };

        let root = div()
            .id("workspace")
            .key_context(context)
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if let Some((x, width)) = this.resizing_list {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.list_width =
                            (width + blackbird::scale::units(e.position.x - x)).clamp(360., 760.);
                        cx.notify();
                    } else {
                        this.resizing_list = None;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.resizing_list = None),
            )
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.update_model(cx, |m, cx| m.move_by(1, cx))
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.update_model(cx, |m, cx| m.move_by(-1, cx))
            }))
            .on_action(cx.listener(|this, _: &OpenSelection, _, cx| {
                this.narrow_reader = true;
                this.update_model(cx, |m, cx| m.select(m.selected.unwrap_or(0), cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ScopeBack, _, cx| {
                this.update_model(cx, |m, cx| m.go_back(cx));
            }))
            .on_action(cx.listener(|this, _: &ScopeForward, _, cx| {
                this.update_model(cx, |m, cx| m.go_forward(cx));
            }))
            .on_action(cx.listener(|this, _: &ChooseScope, window, cx| {
                this.scope_dialog(window, cx);
            }))
            .on_action(cx.listener(|_: &mut Self, _: &FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_: &mut Self, _: &FocusPrevious, window, cx| {
                window.focus_prev(cx);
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
            .on_action(cx.listener(|this, _: &Search, window, cx| this.focus_search(window, cx)))
            .on_action(
                cx.listener(|this, _: &FinishSearch, window, cx| window.focus(&this.focus, cx)),
            )
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.dismiss(window, cx)))
            .on_action(cx.listener(|this, _: &ShowWorkspaceMenu, window, cx| {
                this.show_toolbar_menu(MenuTarget::Workspace, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &ShowScopeMenu, window, cx| this.show_scope_menu(window, cx)),
            )
            .on_action(cx.listener(|this, _: &AddFeed, window, cx| this.add_dialog(window, cx)))
            .on_action(
                cx.listener(|this, _: &ShowSettings, window, cx| this.settings_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowHelp, window, cx| this.help_dialog(window, cx)))
            .on_action(cx.listener(|this, _: &ImportOpml, _, cx| this.import_opml(cx)))
            .on_action(cx.listener(|this, _: &ExportOpml, _, cx| this.export_opml(cx)))
            .on_action(
                cx.listener(|this, _: &SubmitDialog, window, cx| this.submit_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &UndoMarkRead, _, cx| {
                this.update_model(cx, |m, cx| m.undo_mark(cx));
            }))
            .on_action(cx.listener(|this, _: &MarkScopeRead, _, cx| {
                this.mark_scope(this.model.read(cx).filter, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyLink, _, cx| {
                this.reader.update(cx, |reader, cx| reader.copy_link(cx))
            }))
            .on_action(cx.listener(|this, _: &CopyArticleText, _, cx| {
                this.reader.update(cx, |reader, cx| reader.copy_text(cx))
            }))
            .on_action(cx.listener(|this, _: &PageReaderDown, _, cx| {
                this.reader.update(cx, |reader, cx| reader.page(-1., cx))
            }))
            .on_action(cx.listener(|this, _: &PageReaderUp, _, cx| {
                this.reader.update(cx, |reader, cx| reader.page(1., cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                if narrow(window) {
                    this.narrow_folders = !this.narrow_folders;
                    cx.notify();
                } else {
                    let mode = if this.sidebar_visible {
                        PaneMode::Two
                    } else {
                        PaneMode::Three
                    };
                    this.set_pane_mode(mode, cx);
                }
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
                    .when(has_sidebar, |d| d.ml_0())
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_window)
                    .rounded(px(p.radius_panel))
                    .shadow(vec![blackbird::theme::box_shadow(p.shadow_window)])
                    .child(toolbar)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .children(table)
                            .children(divider)
                            .children(reader),
                    )
                    .child(status),
            )
            .children(drawer)
            .children(dialog)
            .children(popup)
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

#[cfg(target_os = "macos")]
fn set_dock_badge(count: Option<i64>) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    if let Some(main_thread) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(main_thread);
        let label = count.map(|count| NSString::from_str(&count.to_string()));
        app.dockTile().setBadgeLabel(label.as_deref());
    }
}
