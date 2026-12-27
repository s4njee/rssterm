//! Workspace commands and their native dialogs.

use std::sync::Arc;

use gpui::{PathPromptOptions, Pixels, Point};
use mkit::context_menu::{ContextMenu, ItemSelected, MenuItem, OpenChanged};
use mkit::select::{OptionItem, Select, ValueChanged};
use mkit::switch::Switch;
use mkit::tabs::{Item as TabItem, Orientation, Tabs};
use mkit::text_field::TextField;
use rss_core::db::repo;
use rss_core::error::{AppError, Result};
use rss_core::settings::{self, RETENTION_CHOICES, SYNC_INTERVAL_CHOICES};
use rss_core::sync::PreparedFeed;
use rss_core::{opml, settings::Settings};

use super::*;

pub(super) struct Popup {
    pub view: Entity<ContextMenu>,
    pub focus_on_render: bool,
    _subscriptions: [Subscription; 2],
}

#[derive(Clone, Copy)]
pub(super) enum MenuTarget {
    Workspace,
    Feed(i64),
    Folder(i64),
}

#[derive(Clone, Copy)]
pub(super) enum Edit {
    NewFolder,
    RenameFeed(i64),
    RenameFolder(i64),
    RemoveFeed(i64),
    DeleteFolder(i64),
}

pub(super) enum Form {
    Help,
    Navigate {
        select: Entity<Select>,
        scopes: Vec<(Filter, bool)>,
    },
    Add {
        url: Entity<TextField>,
        folder: Entity<Select>,
        preview: Option<Arc<PreparedFeed>>,
    },
    Edit {
        edit: Edit,
        subject: String,
        input: Option<Entity<TextField>>,
    },
    Settings(Box<SettingsForm>),
}

pub(super) struct SettingsForm {
    tabs: Entity<Tabs>,
    interval: Entity<Select>,
    retention: Entity<Select>,
    dock_badge: Option<Entity<Switch>>,
    scheme: Entity<Select>,
    accent: Entity<Select>,
    custom_accent: Entity<TextField>,
    background: Entity<Select>,
    scale: Entity<Select>,
    current: Settings,
    prune_count: Option<i64>,
}

impl SettingsForm {
    fn shorter_retention(&self, cx: &App) -> Option<i64> {
        selected_number(&self.retention, cx)
            .filter(|&days| days > 0 && self.current.retention().is_none_or(|old| days < old))
    }
}

pub(super) struct Dialog {
    pub form: Form,
    pub busy: bool,
    pub focus_select_on_render: bool,
    error: Option<String>,
    id: u64,
    _subscriptions: Vec<Subscription>,
}

fn choice(
    cx: &mut Context<Workspace>,
    name: &str,
    values: &[i64],
    current: i64,
    unit: &str,
    zero: &str,
) -> Entity<Select> {
    let options = values
        .iter()
        .map(|n| {
            OptionItem::new(
                n.to_string(),
                if *n == 0 {
                    zero.to_owned()
                } else {
                    format!("{n} {unit}")
                },
            )
        })
        .collect();
    cx.new(|_| Select::new(name, options, Some(current.to_string())))
}

fn selected_number(select: &Entity<Select>, cx: &App) -> Option<i64> {
    select.read(cx).value().and_then(|v| v.parse().ok())
}

impl Workspace {
    fn show_form(
        &mut self,
        form: Form,
        focus: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        self.next_dialog_id += 1;
        let id = self.next_dialog_id;
        let subscriptions = match &form {
            Form::Navigate { select, .. } => {
                let handle = self.window;
                vec![cx.subscribe(select, move |_, _, _: &ValueChanged, cx| {
                    let entity = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, cx| {
                            entity
                                .update(cx, |this, cx| {
                                    if this.dialog.as_ref().is_some_and(|dialog| dialog.id == id) {
                                        this.submit_dialog(window, cx);
                                    }
                                })
                                .ok();
                        });
                    });
                })]
            }
            Form::Settings(form) => vec![
                cx.observe(&form.tabs, |_, _, cx| cx.notify()),
                cx.subscribe(&form.retention, |this, _, _: &ValueChanged, cx| {
                    this.preview_retention(cx)
                }),
                cx.observe(&form.accent, |_, _, cx| cx.notify()),
            ],
            _ => Vec::new(),
        };
        self.dialog = Some(Dialog {
            focus_select_on_render: matches!(form, Form::Navigate { .. }),
            form,
            busy: false,
            error: None,
            id,
            _subscriptions: subscriptions,
        });
        let focus = focus.unwrap_or_else(|| self.dialog_focus.clone());
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
        cx.notify();
    }

    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.dialog {
            if !dialog.busy {
                self.dialog = None;
                window.focus(&self.focus, cx);
                cx.notify();
            }
        } else if self.popup.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            let search = self.search_field.read(cx);
            if narrow(window)
                && !search.focus_handle(cx).is_focused(window)
                && search.text().is_empty()
            {
                if self.narrow_folders {
                    self.narrow_folders = false;
                } else {
                    self.narrow_reader = false;
                }
                cx.notify();
            }
            self.search_field
                .update(cx, |field, cx| field.set_value("", cx));
            self.update_model(cx, |m, cx| m.set_search(String::new(), cx));
            window.focus(&self.focus, cx);
        }
    }

    pub(super) fn focus_search(&self, window: &Window, cx: &mut Context<Self>) {
        let focus = self.search_field.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }

    pub(super) fn scope_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let unread = m.unread_only;
        let mut entries = vec![
            ("All feeds".to_owned(), (Filter::All, false)),
            ("Unread".to_owned(), (Filter::All, true)),
            ("Starred".to_owned(), (Filter::Starred, unread)),
            ("Read later".to_owned(), (Filter::Saved, unread)),
        ];
        for folder in &m.folders {
            entries.push((
                folder.name.clone(),
                (Filter::Folder { id: folder.id }, unread),
            ));
            entries.extend(
                m.feeds
                    .iter()
                    .filter(|feed| feed.folder_id == Some(folder.id))
                    .map(|feed| {
                        (
                            format!("{} / {}", folder.name, feed.title),
                            (Filter::Feed { id: feed.id }, unread),
                        )
                    }),
            );
        }
        entries.extend(
            m.feeds
                .iter()
                .filter(|feed| feed.folder_id.is_none())
                .map(|feed| (feed.title.clone(), (Filter::Feed { id: feed.id }, unread))),
        );
        let current = entries
            .iter()
            .position(|(_, scope)| *scope == (m.filter, unread));
        let (labels, scopes): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        let options = labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| OptionItem::new(index.to_string(), label))
            .collect();
        let select = cx.new(|_| {
            Select::new(
                "Feed, folder, or view",
                options,
                current.map(|i| i.to_string()),
            )
        });
        self.show_form(Form::Navigate { select, scopes }, None, window, cx);
    }

    pub(super) fn focus_dialog_selection(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.dialog
            && std::mem::take(&mut dialog.focus_select_on_render)
            && let Form::Navigate { select, .. } = &dialog.form
        {
            let select = select.downgrade();
            window.defer(cx, move |window, cx| {
                if let Some(select) = select.upgrade() {
                    let focus = select.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
            });
        }
    }

    pub(super) fn add_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let current = match model.filter {
            Filter::Folder { id } => Some(id),
            Filter::Feed { id } => model.feed(id).and_then(|feed| feed.folder_id),
            _ => None,
        };
        let options = std::iter::once(OptionItem::new("", "No folder"))
            .chain(
                model
                    .folders
                    .iter()
                    .map(|f| OptionItem::new(f.id.to_string(), f.name.clone())),
            )
            .collect();
        let url = cx.new(|cx| TextField::new(cx).with_placeholder("Feed or website URL"));
        let folder = cx.new(|_| {
            Select::new(
                "Folder",
                options,
                Some(current.map(|id| id.to_string()).unwrap_or_default()),
            )
        });
        let focus = url.read(cx).focus_handle(cx);
        self.show_form(
            Form::Add {
                url,
                folder,
                preview: None,
            },
            Some(focus),
            window,
            cx,
        );
    }

    pub(super) fn settings_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = cx.new(|_| {
            Tabs::new(
                "Settings sections",
                ["Appearance", "Sync", "Storage", "Keyboard"]
                    .map(|section| TabItem::new(section, section))
                    .into(),
                Some("Appearance".into()),
            )
            .orientation(Orientation::Vertical)
        });
        let current = self.model.read(cx).settings;
        let interval = choice(
            cx,
            "Sync every",
            SYNC_INTERVAL_CHOICES,
            current.sync_interval_minutes,
            "min",
            "Manually",
        );
        let retention = choice(
            cx,
            "Keep read articles",
            RETENTION_CHOICES,
            current.retention_days,
            "days",
            "Forever",
        );
        let appearance = *cx.global::<theme::Appearance>();
        let scheme = cx.new(|_| {
            Select::new(
                "Theme",
                blackbird::theme::Choice::ALL
                    .into_iter()
                    .map(|choice| OptionItem::new(choice.token(), choice.label()))
                    .collect(),
                Some(appearance.choice.token().into()),
            )
        });
        let accent = cx.new(|_| {
            Select::new(
                "Accent",
                ACCENTS
                    .into_iter()
                    .map(|(label, _)| OptionItem::new(label, label))
                    .chain(std::iter::once(OptionItem::new(CUSTOM, CUSTOM)))
                    .collect(),
                Some(
                    ACCENTS
                        .iter()
                        .find(|(_, rgb)| *rgb == appearance.accent)
                        .map_or(CUSTOM, |(label, _)| *label)
                        .into(),
                ),
            )
        });
        let [red, green, blue] = appearance.accent;
        let custom_accent = cx.new(|cx| {
            TextField::new(cx)
                .with_label("Custom accent")
                .with_placeholder("#RRGGBB")
                .controlled(format!("#{red:02X}{green:02X}{blue:02X}"))
        });
        let background = cx.new(|_| {
            Select::new(
                "Background",
                theme::Background::OPTIONS
                    .into_iter()
                    .map(|(_, label)| OptionItem::new(label, label))
                    .collect(),
                theme::Background::OPTIONS
                    .into_iter()
                    .find(|(background, _)| *background == appearance.background)
                    .map(|(_, label)| label.into()),
            )
        });
        let scale = cx.new(|_| {
            Select::new(
                "Interface scale",
                [80, 90, 100, 110, 125, 150, 160]
                    .into_iter()
                    .map(|scale| OptionItem::new(scale.to_string(), format!("{scale}%")))
                    .collect(),
                Some(appearance.scale.to_string()),
            )
        });
        let dock_badge = cfg!(target_os = "macos")
            .then(|| cx.new(|_| Switch::new("Dock unread badge", current.show_dock_badge)));
        self.show_form(
            Form::Settings(Box::new(SettingsForm {
                tabs,
                interval,
                retention,
                dock_badge,
                scheme,
                accent,
                custom_accent,
                background,
                scale,
                current,
                prune_count: None,
            })),
            None,
            window,
            cx,
        );
    }

    fn preview_retention(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog {
            id,
            form: Form::Settings(form),
            ..
        }) = self.dialog.as_mut()
        else {
            return;
        };
        let id = *id;
        form.prune_count = None;
        cx.notify();
        let Some(days) = form.shorter_retention(cx) else {
            return;
        };
        let count = self
            .model
            .read(cx)
            .db(move |conn| repo::count_prunable_articles(conn, days));
        cx.spawn(async move |this, cx| {
            let count = count.await.ok();
            this.update(cx, |this, cx| {
                let Some(dialog) = this.dialog.as_mut().filter(|dialog| dialog.id == id) else {
                    return;
                };
                if let Form::Settings(form) = &mut dialog.form
                    && form.shorter_retention(cx) == Some(days)
                {
                    form.prune_count = count;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn help_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_form(Form::Help, None, window, cx);
    }

    fn edit_dialog(
        &mut self,
        edit: Edit,
        subject: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = match edit {
            Edit::NewFolder | Edit::RenameFeed(_) | Edit::RenameFolder(_) => Some(cx.new(|cx| {
                TextField::new(cx)
                    .with_placeholder("Name")
                    .controlled(subject.clone())
            })),
            Edit::RemoveFeed(_) | Edit::DeleteFolder(_) => None,
        };
        let focus = input.as_ref().map(|input| input.read(cx).focus_handle(cx));
        self.show_form(
            Form::Edit {
                edit,
                subject,
                input,
            },
            focus,
            window,
            cx,
        );
    }

    pub(super) fn show_scope_menu(&mut self, window: &Window, cx: &mut Context<Self>) {
        let target = match self.model.read(cx).filter {
            Filter::Feed { id } => MenuTarget::Feed(id),
            Filter::Folder { id } => MenuTarget::Folder(id),
            _ => MenuTarget::Workspace,
        };
        self.show_toolbar_menu(target, window, cx);
    }

    pub(super) fn show_toolbar_menu(
        &mut self,
        target: MenuTarget,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.show_menu(
            target,
            gpui::point(window.viewport_size().width - px(260.), px(BAR + INSET)),
            window,
            cx,
        );
    }

    pub(super) fn show_menu(
        &mut self,
        target: MenuTarget,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let m = self.model.read(cx);
        let items = match target {
            MenuTarget::Workspace => {
                let mut items = vec![
                    MenuItem::new("navigate", "Go to feed or view…").shortcut("g f"),
                    MenuItem::new("add", "Add feed…").shortcut("a"),
                    MenuItem::new("folder", "New folder…"),
                    MenuItem::separator(),
                    MenuItem::new("import", "Import OPML…"),
                    MenuItem::new("export", "Export OPML…"),
                    MenuItem::separator(),
                    MenuItem::new(
                        "unread",
                        if m.unread_only {
                            "Show read and unread"
                        } else {
                            "Show unread only"
                        },
                    )
                    .shortcut("u"),
                ];
                if !narrow(window) {
                    let max = self.max_list_width(window);
                    let width = self.list_width.clamp(360., max);
                    let reader_only = self.pane_mode == PaneMode::Reader;
                    items.push(MenuItem::new("layout", "Layout").submenu(vec![
                            MenuItem::new("three-panes", "Three panes")
                                .disabled(self.pane_mode == PaneMode::Three),
                            MenuItem::new("two-panes", "List and reader")
                                .disabled(self.pane_mode == PaneMode::Two),
                            MenuItem::new("reader-pane", "Reader only").disabled(reader_only),
                            MenuItem::separator(),
                            MenuItem::new("narrow-list", "Narrow list")
                                .disabled(reader_only || width <= 360.),
                            MenuItem::new("widen-list", "Widen list")
                                .disabled(reader_only || width >= max),
                        ]));
                }
                items.extend([
                    MenuItem::new("settings", "Settings…").shortcut(","),
                    MenuItem::new("help", "Keyboard shortcuts").shortcut("?"),
                ]);
                if let Some(article) = &m.article {
                    items.push(MenuItem::separator());
                    items.push(
                        MenuItem::new("copy-link", "Copy article link")
                            .shortcut("y")
                            .disabled(article.url.is_none()),
                    );
                    items.push(MenuItem::new("copy-text", "Copy article text").shortcut("⇧Y"));
                }
                items
            }
            MenuTarget::Feed(id) => {
                let Some(feed) = m.feed(id) else { return };
                let destination = std::iter::once(
                    MenuItem::new("move:", "No folder").disabled(feed.folder_id.is_none()),
                )
                .chain(m.folders.iter().map(|f| {
                    MenuItem::new(format!("move:{}", f.id), f.name.clone())
                        .disabled(feed.folder_id == Some(f.id))
                }))
                .collect();
                vec![
                    MenuItem::new("mark", "Mark feed read"),
                    MenuItem::new("refresh", "Refresh feed"),
                    MenuItem::separator(),
                    MenuItem::new("rename", "Rename feed…"),
                    MenuItem::new("move", "Move to").submenu(destination),
                    MenuItem::new(
                        "full-content",
                        if feed.fetch_full_content {
                            "Stop fetching full content"
                        } else {
                            "Fetch full content"
                        },
                    ),
                    MenuItem::new("remove", "Unsubscribe…").destructive(true),
                ]
            }
            MenuTarget::Folder(id) => {
                let Some(folder) = m.folder(id) else { return };
                vec![
                    MenuItem::new("mark", "Mark folder read"),
                    MenuItem::new(
                        "toggle-folder",
                        if folder.collapsed {
                            "Expand folder"
                        } else {
                            "Collapse folder"
                        },
                    ),
                    MenuItem::new("rename", "Rename folder…"),
                    MenuItem::new("remove", "Delete folder…").destructive(true),
                ]
            }
        };
        let root_focus = self.focus.clone();
        let view = cx.new(|cx| {
            let mut menu = ContextMenu::new(items)
                .anchor_at(position)
                .return_focus_to(&root_focus);
            menu.set_open(true, cx);
            menu
        });
        let handle = self.window;
        let subscriptions = [
            cx.subscribe(&view, move |this, _, selected: &ItemSelected, cx| {
                let selected = selected.0.clone();
                let entity = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        entity
                            .update(cx, |this, cx| {
                                window.focus(&this.focus, cx);
                                this.choose_menu_item(target, &selected, window, cx);
                            })
                            .ok();
                    });
                });
                this.popup = None;
                cx.notify();
            }),
            cx.subscribe(&view, move |this, _, OpenChanged(open), cx| {
                if !open {
                    this.popup = None;
                    let focus = this.focus.clone();
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, cx| window.focus(&focus, cx));
                    });
                    cx.notify();
                }
            }),
        ];
        self.popup = Some(Popup {
            view,
            focus_on_render: true,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn choose_menu_item(
        &mut self,
        target: MenuTarget,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (target, item) {
            (MenuTarget::Workspace, "navigate") => self.scope_dialog(window, cx),
            (MenuTarget::Workspace, "add") => self.add_dialog(window, cx),
            (MenuTarget::Workspace, "folder") => {
                self.edit_dialog(Edit::NewFolder, String::new(), window, cx)
            }
            (MenuTarget::Workspace, "import") => self.import_opml(cx),
            (MenuTarget::Workspace, "export") => self.export_opml(cx),
            (MenuTarget::Workspace, "settings") => self.settings_dialog(window, cx),
            (MenuTarget::Workspace, "help") => self.help_dialog(window, cx),
            (MenuTarget::Workspace, "unread") => {
                self.update_model(cx, |m, cx| m.toggle_unread_only(cx));
            }
            (MenuTarget::Workspace, "three-panes") => self.set_pane_mode(PaneMode::Three, cx),
            (MenuTarget::Workspace, "two-panes") => self.set_pane_mode(PaneMode::Two, cx),
            (MenuTarget::Workspace, "reader-pane") => self.set_pane_mode(PaneMode::Reader, cx),
            (MenuTarget::Workspace, "narrow-list" | "widen-list") => {
                let max = self.max_list_width(window);
                let step = if item == "narrow-list" { -40. } else { 40. };
                let width = self.list_width.clamp(360., max);
                self.list_width = (width + step).clamp(360., max);
                cx.notify();
            }
            (MenuTarget::Workspace, "copy-link") => {
                self.reader.update(cx, |reader, cx| reader.copy_link(cx));
            }
            (MenuTarget::Workspace, "copy-text") => {
                self.reader.update(cx, |reader, cx| reader.copy_text(cx));
            }
            (MenuTarget::Feed(id), "mark") => self.mark_scope(Filter::Feed { id }, cx),
            (MenuTarget::Folder(id), "mark") => self.mark_scope(Filter::Folder { id }, cx),
            (MenuTarget::Folder(id), "toggle-folder") => {
                self.update_model(cx, |m, cx| {
                    if let Some(folder) = m.folder(id) {
                        m.set_folder_collapsed(id, !folder.collapsed, cx);
                    }
                });
            }
            (MenuTarget::Feed(id), "full-content") => {
                let m = self.model.read(cx);
                let Some(feed) = m.feed(id) else { return };
                let enable = !feed.fetch_full_content;
                let model = self.model.clone();
                let syncer = m.syncer();
                let update = m.db(move |conn| repo::set_fetch_full_content(conn, id, enable));
                cx.spawn(async move |_, cx| {
                    let result = update.await.map(|()| {
                        if enable {
                            if let Some(syncer) = syncer {
                                syncer.refresh_feed(id);
                            }
                            "Full-content fetching enabled".into()
                        } else {
                            "Full-content fetching disabled".into()
                        }
                    });
                    model.update(cx, |m, cx| m.report(result, cx));
                })
                .detach();
            }
            (MenuTarget::Feed(id), "refresh") => {
                if let Some(syncer) = self.model.read(cx).syncer() {
                    syncer.refresh_feed(id);
                }
            }
            (MenuTarget::Feed(id), "rename" | "remove") => {
                if let Some(subject) = self.model.read(cx).feed(id).map(|f| f.title.clone()) {
                    let edit = if item == "rename" {
                        Edit::RenameFeed(id)
                    } else {
                        Edit::RemoveFeed(id)
                    };
                    self.edit_dialog(edit, subject, window, cx);
                }
            }
            (MenuTarget::Folder(id), "rename" | "remove") => {
                if let Some(subject) = self.model.read(cx).folder(id).map(|f| f.name.clone()) {
                    let edit = if item == "rename" {
                        Edit::RenameFolder(id)
                    } else {
                        Edit::DeleteFolder(id)
                    };
                    self.edit_dialog(edit, subject, window, cx);
                }
            }
            (MenuTarget::Feed(id), move_to) if move_to.starts_with("move:") => {
                let folder = move_to[5..].parse().ok();
                self.run_change(
                    move |conn| {
                        repo::move_feed(conn, id, folder)?;
                        Ok("Feed moved".into())
                    },
                    cx,
                );
            }
            _ => {}
        }
    }

    fn run_change(
        &self,
        update: impl FnOnce(&rusqlite::Connection) -> Result<String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let model = self.model.clone();
        let future = model.read(cx).db(update);
        cx.spawn(async move |_, cx| {
            let result = future.await;
            model.update(cx, |m, cx| m.report(result, cx));
        })
        .detach();
    }

    pub(super) fn mark_scope(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let scope = match filter {
            Filter::All => "All feeds".into(),
            Filter::Saved => "Read later".into(),
            Filter::Starred => "Starred".into(),
            Filter::Feed { id } => m.feed(id).map(|f| f.title.clone()).unwrap_or_default(),
            Filter::Folder { id } => m.folder(id).map(|f| f.name.clone()).unwrap_or_default(),
        };
        self.update_model(cx, |m, cx| m.mark_scope_read(filter, scope, cx));
    }

    pub(super) fn import_opml(&self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import OPML".into()),
        });
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            let result = match paths.await {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else {
                        return;
                    };
                    let future = model.update(cx, |m, _| {
                        m.db(move |conn| {
                            let xml = std::fs::read_to_string(path).map_err(file_error)?;
                            let entries = opml::parse_opml(&xml)?;
                            let tx = conn.unchecked_transaction()?;
                            let report = opml::import_feeds(&tx, &entries)?;
                            tx.commit()?;
                            Ok(format!(
                                "Imported {} feeds · {} duplicates · {} failed",
                                report.feeds_added,
                                report.feeds_skipped,
                                report.errors.len()
                            ))
                        })
                    });
                    future.await
                }
                Ok(Ok(None)) => return,
                Ok(Err(error)) => Err(file_error(error)),
                Err(error) => Err(file_error(error)),
            };
            model.update(cx, |m, cx| m.report(result, cx));
        })
        .detach();
    }

    pub(super) fn export_opml(&self, cx: &mut Context<Self>) {
        let directory = dirs::document_dir().unwrap_or_else(std::env::temp_dir);
        let path = cx.prompt_for_new_path(&directory, Some("rssterm.opml"));
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            let result = match path.await {
                Ok(Ok(Some(path))) => {
                    let future = model.update(cx, |m, _| {
                        m.db(move |conn| {
                            let xml = opml::build_opml(
                                &repo::list_folders(conn)?,
                                &repo::list_feeds(conn)?,
                            );
                            std::fs::write(path, xml).map_err(file_error)?;
                            Ok("Exported subscriptions".into())
                        })
                    });
                    future.await
                }
                Ok(Ok(None)) => return,
                Ok(Err(error)) => Err(file_error(error)),
                Err(error) => Err(file_error(error)),
            };
            model.update(cx, |m, cx| m.report(result, cx));
        })
        .detach();
    }

    pub(super) fn submit_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.as_mut().filter(|d| !d.busy) else {
            return;
        };
        let id = dialog.id;
        let model = self.model.clone();
        let change: DialogMutation = match &dialog.form {
            Form::Help => {
                self.dismiss(window, cx);
                return;
            }
            Form::Navigate { select, scopes } => {
                let index = select
                    .read(cx)
                    .value()
                    .and_then(|value| value.parse::<usize>().ok());
                if let Some(&(filter, unread)) = index.and_then(|index| scopes.get(index)) {
                    self.narrow_reader = false;
                    self.narrow_folders = false;
                    self.update_model(cx, |m, cx| m.set_view(filter, unread, cx));
                    self.dismiss(window, cx);
                }
                return;
            }
            Form::Add {
                url,
                folder,
                preview,
            } => {
                if let Some(preview) = preview.clone() {
                    let folder = selected_number(folder, cx);
                    Box::new(move |conn| {
                        let feed = preview.subscribe(conn, folder)?;
                        Ok(Applied::Added(feed))
                    })
                } else {
                    let input = url.read(cx).text().trim().to_owned();
                    if input.is_empty() {
                        return;
                    }
                    let Some(syncer) = model.read(cx).syncer() else {
                        return;
                    };
                    dialog.busy = true;
                    dialog.error = None;
                    url.update(cx, |field, cx| {
                        field.set_disabled(true);
                        cx.notify();
                    });
                    window.focus(&self.dialog_focus, cx);
                    cx.spawn_in(window, async move |this, cx| {
                        let result = syncer.prepare_feed(input).await;
                        this.update_in(cx, |this, window, cx| {
                            let Some(dialog) = this.dialog.as_mut().filter(|d| d.id == id) else {
                                return;
                            };
                            let Form::Add { url, preview, .. } = &mut dialog.form else {
                                return;
                            };
                            dialog.busy = false;
                            match result {
                                Ok(feed) => *preview = Some(Arc::new(feed)),
                                Err(error) => {
                                    dialog.error = Some(error.to_string());
                                    url.update(cx, |field, cx| {
                                        field.set_disabled(false);
                                        cx.notify();
                                    });
                                    let focus = url.read(cx).focus_handle(cx);
                                    window.defer(cx, move |window, cx| window.focus(&focus, cx));
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                    cx.notify();
                    return;
                }
            }
            Form::Edit { edit, input, .. } => {
                let name = input
                    .as_ref()
                    .map(|input| input.read(cx).text().trim().to_owned());
                if name.as_ref().is_some_and(|name| name.is_empty()) {
                    return;
                }
                let edit = *edit;
                let name = name.unwrap_or_default();
                Box::new(move |conn| {
                    let message = match edit {
                        Edit::NewFolder => {
                            repo::create_folder(conn, &name)?;
                            "Folder created"
                        }
                        Edit::RenameFeed(id) => {
                            repo::rename_feed(conn, id, &name)?;
                            "Feed renamed"
                        }
                        Edit::RenameFolder(id) => {
                            repo::rename_folder(conn, id, &name)?;
                            "Folder renamed"
                        }
                        Edit::RemoveFeed(id) => {
                            repo::remove_feed(conn, id)?;
                            "Unsubscribed"
                        }
                        Edit::DeleteFolder(id) => {
                            repo::delete_folder(conn, id)?;
                            "Folder deleted"
                        }
                    };
                    Ok(Applied::Edited(edit, message))
                })
            }
            Form::Settings(form) => {
                let SettingsForm {
                    tabs,
                    interval,
                    retention,
                    dock_badge,
                    scheme,
                    accent,
                    custom_accent,
                    background,
                    scale,
                    current,
                    ..
                } = form.as_ref();
                let wanted = Settings {
                    sync_interval_minutes: selected_number(interval, cx)
                        .unwrap_or(current.sync_interval_minutes),
                    retention_days: selected_number(retention, cx)
                        .unwrap_or(current.retention_days),
                    show_dock_badge: dock_badge
                        .as_ref()
                        .map_or(current.show_dock_badge, |badge| badge.read(cx).is_checked()),
                };
                let old_appearance = *cx.global::<theme::Appearance>();
                let accent = match accent.read(cx).value() {
                    Some(CUSTOM) => {
                        let Some(rgb) = parse_hex_colour(custom_accent.read(cx).text()) else {
                            tabs.update(cx, |tabs, cx| {
                                tabs.set_value(Some("Appearance".into()), cx)
                            });
                            dialog.error =
                                Some("Enter a six-digit hex colour, such as #3478F6.".into());
                            cx.notify();
                            return;
                        };
                        rgb
                    }
                    selected => ACCENTS
                        .iter()
                        .find(|(name, _)| Some(*name) == selected)
                        .map_or(old_appearance.accent, |(_, rgb)| *rgb),
                };
                let appearance = theme::Appearance {
                    choice: scheme
                        .read(cx)
                        .value()
                        .and_then(blackbird::theme::Choice::from_token)
                        .unwrap_or(old_appearance.choice),
                    accent,
                    background: theme::Background::OPTIONS
                        .into_iter()
                        .find(|(_, label)| Some(*label) == background.read(cx).value())
                        .map_or(old_appearance.background, |(background, _)| background),
                    scale: selected_number(scale, cx).unwrap_or(old_appearance.scale),
                };
                Box::new(move |conn| {
                    let tx = conn.unchecked_transaction()?;
                    let old = settings::load(&tx)?;
                    let saved = settings::save(&tx, wanted)?;
                    let count = match saved.retention() {
                        Some(days) if old.retention().is_none_or(|old| days < old) => {
                            repo::prune_articles(&tx, days)?
                        }
                        _ => 0,
                    };
                    appearance.save(&tx)?;
                    tx.commit()?;
                    Ok(Applied::Settings(saved, count, appearance))
                })
            }
        };
        dialog.busy = true;
        dialog.error = None;
        let pending = model.read(cx).db(change);
        cx.spawn_in(window, async move |this, cx| {
            let result = pending.await;
            this.update_in(cx, |this, window, cx| {
                let Some(dialog) = this.dialog.as_mut().filter(|d| d.id == id) else {
                    return;
                };
                dialog.busy = false;
                match result {
                    Ok(applied) => {
                        model.update(cx, |m, cx| {
                            let message = match applied {
                                Applied::Added(feed) => {
                                    m.set_filter(Filter::Feed { id: feed.id }, cx);
                                    format!("Subscribed to {}", feed.title)
                                }
                                Applied::Edited(edit, message) => {
                                    match edit {
                                        Edit::RemoveFeed(id)
                                            if m.filter == (Filter::Feed { id }) =>
                                        {
                                            m.go_up(cx)
                                        }
                                        Edit::DeleteFolder(id)
                                            if m.filter == (Filter::Folder { id }) =>
                                        {
                                            m.go_up(cx)
                                        }
                                        _ => {}
                                    }
                                    message.into()
                                }
                                Applied::Settings(saved, count, appearance) => {
                                    m.apply_settings(saved);
                                    appearance.apply(window.appearance(), cx);
                                    if count == 0 {
                                        "Settings saved".into()
                                    } else {
                                        format!("Settings saved · pruned {count} articles")
                                    }
                                }
                            };
                            m.report(Ok(message), cx);
                        });
                        this.dismiss(window, cx);
                    }
                    Err(error) => {
                        dialog.error = Some(error.to_string());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn dialog_element(
        &self,
        p: Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.dialog.as_ref()?;
        let content_height = (window.viewport_size().height - px(172.)).min(px(400.));
        let (title, label, danger, body) = match &dialog.form {
            Form::Help => (
                "Keyboard shortcuts",
                "Done",
                false,
                keyboard_table(p, content_height),
            ),
            Form::Navigate { select, .. } => {
                ("Go to", "Open", false, select.clone().into_any_element())
            }
            Form::Add {
                url,
                folder,
                preview,
            } => (
                "Add feed",
                if preview.is_some() {
                    "Subscribe"
                } else {
                    "Find feed"
                },
                false,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(url.clone())
                    .child(folder.clone())
                    .when_some(preview.as_ref(), |d, feed| {
                        d.child(
                            div()
                                .p(px(12.))
                                .rounded(px(p.radius_card))
                                .bg(p.bg_control)
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(feed.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(p.text_muted)
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(feed.url.to_string()),
                                )
                                .child(format!("{} articles", feed.article_count())),
                        )
                    })
                    .into_any_element(),
            ),
            Form::Edit {
                edit,
                subject,
                input,
            } => {
                let (title, label, description) = match edit {
                    Edit::NewFolder => ("New folder", "Create", None),
                    Edit::RenameFeed(_) => ("Rename feed", "Save", None),
                    Edit::RenameFolder(_) => ("Rename folder", "Save", None),
                    Edit::RemoveFeed(_) => (
                        "Unsubscribe",
                        "Unsubscribe",
                        Some(format!(
                            "Remove “{subject}” and all of its articles, including starred and saved articles?"
                        )),
                    ),
                    Edit::DeleteFolder(_) => (
                        "Delete folder",
                        "Delete folder",
                        Some(format!(
                            "Delete “{subject}”? Its feeds will move out of the folder."
                        )),
                    ),
                };
                (
                    title,
                    label,
                    description.is_some(),
                    div()
                        .children(description)
                        .children(input.clone())
                        .into_any_element(),
                )
            }
            Form::Settings(form) => {
                let SettingsForm {
                    tabs,
                    interval,
                    retention,
                    dock_badge,
                    scheme,
                    accent,
                    custom_accent,
                    background,
                    scale,
                    ..
                } = form.as_ref();
                let panel = div()
                    .id("settings-panel")
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .max_h(content_height)
                    .overflow_y_scroll();
                let section = match tabs.read(cx).value() {
                    Some("Sync") => panel.child(interval.clone()),
                    Some("Storage") => panel.child(retention.clone()),
                    Some("Keyboard") => panel.child(keyboard_table(p, content_height)),
                    _ => panel
                        .child(scheme.clone())
                        .child(accent.clone())
                        .when(accent.read(cx).value() == Some(CUSTOM), |panel| {
                            panel.child(custom_accent.clone())
                        })
                        .child(background.clone())
                        .child(scale.clone())
                        .children(dock_badge.clone()),
                };
                (
                    "Settings",
                    "Save",
                    false,
                    div().flex().flex_col().gap(px(12.))
                        .child(div().flex().items_start().gap(px(16.))
                            .child(div().w(px(112.)).flex_shrink_0().child(tabs.clone()))
                            .child(section.flex_1().min_w_0()))
                        .when_some(form.shorter_retention(cx), |body, days| {
                            let count = form.prune_count.map_or_else(String::new, |count| {
                                format!(" Currently {count} articles qualify.")
                            });
                            body.child(div().text_color(p.status_warn).child(format!(
                                "Saving deletes eligible articles read over {days} days ago.{count} Starred, saved, and unread articles are kept."
                            )))
                        })
                        .into_any_element(),
                )
            }
        };
        let busy = dialog.busy;
        let error = dialog.error.clone();
        Some(
            div()
                .id("dialog-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::rgba(0x00000085))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .id("dialog")
                        .track_focus(&self.dialog_focus)
                        .w(px(468.))
                        .max_w_full()
                        .p(px(20.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .bg(p.bg_elevated)
                        .border_1()
                        .border_color(p.border_window)
                        .rounded(px(p.radius_panel))
                        .shadow(vec![blackbird::theme::box_shadow(p.shadow_window)])
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(title),
                        )
                        .child(body)
                        .when_some(error, |d, error| {
                            d.child(div().text_color(p.status_error).child(error))
                        })
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .when(!matches!(dialog.form, Form::Help), |d| {
                                    d.child(
                                        command_button("dialog-cancel", "Cancel", false, p)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.dismiss(window, cx)
                                            })),
                                    )
                                })
                                .child(
                                    command_button(
                                        "dialog-submit",
                                        if busy { "Working…" } else { label },
                                        danger,
                                        p,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.submit_dialog(window, cx),
                                    )),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

pub(super) fn command_button(
    id: &'static str,
    label: &'static str,
    danger: bool,
    p: Palette,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(11.))
        .py(px(5.))
        .rounded(px(p.radius_control))
        .border_1()
        .border_color(p.border_control)
        .bg(p.bg_control)
        .text_color(if danger {
            p.status_error
        } else {
            p.text_primary
        })
        .hover(|d| d.bg(p.bg_control_active))
        .child(label)
}

type DialogMutation = Box<dyn FnOnce(&rusqlite::Connection) -> Result<Applied> + Send>;

enum Applied {
    Added(Feed),
    Edited(Edit, &'static str),
    Settings(Settings, usize, theme::Appearance),
}

fn file_error(error: impl std::fmt::Display) -> AppError {
    AppError::Other(format!("OPML: {error}"))
}

fn keyboard_table(p: Palette, height: Pixels) -> AnyElement {
    div()
        .id("key-help")
        .max_h(height)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(5.))
        .children(keys::table().into_iter().map(|(key, _, description)| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().w(px(88.)).flex_shrink_0().child(kbd(key, p)))
                .child(description)
        }))
        .into_any_element()
}

fn parse_hex_colour(input: &str) -> Option<[u8; 3]> {
    let input = input.trim();
    let input = input.strip_prefix('#').unwrap_or(input);
    if input.len() != 6 || !input.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(input, 16).ok()?.to_be_bytes();
    Some([red, green, blue])
}

const CUSTOM: &str = "Custom";
const ACCENTS: [(&str, [u8; 3]); 8] = [
    ("Blue", [0x34, 0x78, 0xf6]),
    ("Purple", [0x9b, 0x59, 0xd0]),
    ("Pink", [0xe0, 0x56, 0x9e]),
    ("Red", theme::RED),
    ("Orange", [0xf0, 0x8c, 0x2c]),
    ("Yellow", [0xe7, 0xb4, 0x16]),
    ("Green", [0x3f, 0xa9, 0x4f]),
    ("Graphite", [0x8e, 0x8e, 0x93]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn keyboard_can_select_a_feed_and_use_its_menu(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let db = crate::demo::database().unwrap();
        let model = cx.new(|cx| AppModel::new(db, None, None, cx));
        let (workspace, window) =
            cx.add_window_view(|window, cx| Workspace::new(model.clone(), window, cx));
        window.simulate_resize(gpui::size(px(1420.), px(900.)));
        window.run_until_parked();

        window.simulate_keystrokes("g f enter home down down down down down enter");
        window.run_until_parked();
        let feed = model.read_with(window, |m, _| {
            let Filter::Feed { id } = m.filter else {
                panic!("expected a feed");
            };
            assert_eq!(m.feed(id).unwrap().title, "Systems Notebook");
            id
        });
        assert!(workspace.read_with(window, |this, _| this.dialog.is_none()));

        window.simulate_keystrokes("g m enter");
        window.run_until_parked();
        model.read_with(window, |m, _| {
            assert_eq!(m.feed(feed).unwrap().unread_count, 0);
            assert!(m.summary.total > 0);
        });
        assert!(workspace.read_with(window, |this, _| this.popup.is_none()));
        window.simulate_keystrokes("f10");
        assert!(workspace.read_with(window, |this, _| this.popup.is_some()));
        window.simulate_keystrokes("escape");
        assert!(workspace.read_with(window, |this, _| this.popup.is_none()));
        window.simulate_keystrokes("f10 home down down down down down down right home down enter");
        assert!(workspace.read_with(window, |this, _| this.pane_mode == PaneMode::Reader));
    }

    #[gpui::test]
    fn escape_returns_from_the_reader_in_a_narrow_window(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let db = crate::demo::database().unwrap();
        let model = cx.new(|cx| AppModel::new(db, None, None, cx));
        let (workspace, window) =
            cx.add_window_view(|window, cx| Workspace::new(model.clone(), window, cx));
        window.simulate_resize(gpui::size(px(780.), px(900.)));
        window.run_until_parked();
        window.simulate_keystrokes("enter");
        assert!(workspace.read_with(window, |this, _| this.narrow_reader));
        assert!(model.read_with(window, |m, _| m.selected.is_some()));
        window.simulate_keystrokes("escape");
        assert!(!workspace.read_with(window, |this, _| this.narrow_reader));
    }

    #[gpui::test]
    fn settings_sections_can_be_opened_from_the_keyboard(cx: &mut gpui::TestAppContext) {
        cx.update(crate::init);
        let db = crate::demo::database().unwrap();
        let model = cx.new(|cx| AppModel::new(db, None, None, cx));
        let (workspace, window) =
            cx.add_window_view(|window, cx| Workspace::new(model, window, cx));

        window.simulate_keystrokes(",");
        window.simulate_keystrokes("tab down enter");
        workspace.read_with(window, |workspace, cx| {
            let Some(Dialog {
                form: Form::Settings(form),
                ..
            }) = &workspace.dialog
            else {
                panic!("settings closed before changing sections");
            };
            assert_eq!(form.tabs.read(cx).value(), Some("Sync"));
        });
    }
}
