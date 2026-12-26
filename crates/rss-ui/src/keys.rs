//! One table for the keys (plan-gpui.md §7). G2 has the moves and the flags; the rest of the
//! README's table arrives with the features it drives (G3, G4).

use gpui::{App, KeyBinding, actions};

actions!(
    rssterm,
    [
        SelectNext,
        SelectPrevious,
        SelectFirst,
        SelectLast,
        ToggleUnreadOnly,
        RefreshAll,
        ToggleRead,
        ToggleStar,
        ToggleSaved,
        OpenOriginal,
        GoUp,
        ToggleSidebar,
        Quit,
    ]
);

/// The key context the workspace sets.
pub const CONTEXT: &str = "Workspace";

/// `(keys, action, what it does)`: the bindings, and what a help table would say about them.
pub fn table() -> Vec<(&'static str, KeyBinding, &'static str)> {
    let ctx = Some(CONTEXT);
    vec![
        ("j", KeyBinding::new("j", SelectNext, ctx), "next article"),
        (
            "↓",
            KeyBinding::new("down", SelectNext, ctx),
            "next article",
        ),
        (
            "k",
            KeyBinding::new("k", SelectPrevious, ctx),
            "previous article",
        ),
        (
            "↑",
            KeyBinding::new("up", SelectPrevious, ctx),
            "previous article",
        ),
        (
            "gg",
            KeyBinding::new("g g", SelectFirst, ctx),
            "first article",
        ),
        (
            "home",
            KeyBinding::new("home", SelectFirst, ctx),
            "first article",
        ),
        (
            "G",
            KeyBinding::new("shift-g", SelectLast, ctx),
            "last article",
        ),
        (
            "end",
            KeyBinding::new("end", SelectLast, ctx),
            "last article",
        ),
        (
            "u",
            KeyBinding::new("u", ToggleUnreadOnly, ctx),
            "show unread only",
        ),
        (
            "r",
            KeyBinding::new("r", RefreshAll, ctx),
            "refresh all feeds",
        ),
        (
            "⌘R",
            KeyBinding::new("cmd-r", RefreshAll, ctx),
            "refresh all feeds",
        ),
        (
            "F5",
            KeyBinding::new("f5", RefreshAll, ctx),
            "refresh all feeds",
        ),
        (
            "m",
            KeyBinding::new("m", ToggleRead, ctx),
            "mark read / unread",
        ),
        ("s", KeyBinding::new("s", ToggleStar, ctx), "star"),
        (
            "d",
            KeyBinding::new("d", ToggleSaved, ctx),
            "save for later",
        ),
        (
            "o",
            KeyBinding::new("o", OpenOriginal, ctx),
            "open the original",
        ),
        (
            "⌘↑",
            KeyBinding::new("cmd-up", GoUp, ctx),
            "up to the folder",
        ),
        (
            "⌘⇧S",
            KeyBinding::new("cmd-shift-s", ToggleSidebar, ctx),
            "show / hide the sidebar",
        ),
        ("⌘Q", KeyBinding::new("cmd-q", Quit, None), "quit"),
    ]
}

pub fn bind(cx: &mut App) {
    cx.bind_keys(table().into_iter().map(|(_, binding, _)| binding));
}
