//! One table for the keys (plan-gpui.md §7). G2 has the moves and the flags; the rest of the
//! README's table arrives with the features it drives (G3, G4).

use gpui::{App, KeyBinding, actions};

actions!(
    rssterm,
    [
        SelectNext,
        OpenSelection,
        ScopeBack,
        ScopeForward,
        ChooseScope,
        FocusNext,
        FocusPrevious,
        SelectPrevious,
        SelectFirst,
        SelectLast,
        ToggleUnreadOnly,
        RefreshAll,
        ToggleRead,
        ToggleStar,
        ToggleSaved,
        OpenOriginal,
        CopyLink,
        CopyArticleText,
        CopySelection,
        SelectReaderText,
        ToggleCommentReplies,
        PageReaderDown,
        PageReaderUp,
        GoUp,
        ToggleSidebar,
        Quit,
        Search,
        FinishSearch,
        Dismiss,
        AddFeed,
        ShowSettings,
        ShowHelp,
        ShowWorkspaceMenu,
        ShowScopeMenu,
        ImportOpml,
        ExportOpml,
        MarkScopeRead,
        UndoMarkRead,
        SubmitDialog,
    ]
);

/// The key context the workspace sets.
pub const CONTEXT: &str = "Workspace";
pub const INPUT_CONTEXT: &str = "WorkspaceInput";
pub const DIALOG_CONTEXT: &str = "WorkspaceDialog";
pub const COMMENT_REPLIES_CONTEXT: &str = "CommentReplies";

/// `(keys, action, what it does)`: the bindings, and what a help table would say about them.
pub fn table() -> Vec<(&'static str, KeyBinding, &'static str)> {
    let ctx = Some(CONTEXT);
    let active_window = Some("Workspace || WorkspaceInput");
    let focus_navigation = Some("Workspace || WorkspaceInput || WorkspaceDialog");
    vec![
        (
            "↵",
            KeyBinding::new("enter", OpenSelection, ctx),
            "open selected article",
        ),
        (
            "⌘[",
            KeyBinding::new("cmd-[", ScopeBack, ctx),
            "previous feed or view",
        ),
        (
            "⌘]",
            KeyBinding::new("cmd-]", ScopeForward, ctx),
            "next feed or view",
        ),
        (
            "gf",
            KeyBinding::new("g f", ChooseScope, ctx),
            "choose a feed, folder, or view",
        ),
        (
            "Tab",
            KeyBinding::new("tab", FocusNext, focus_navigation),
            "next control",
        ),
        (
            "⇧Tab",
            KeyBinding::new("shift-tab", FocusPrevious, focus_navigation),
            "previous control",
        ),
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
            "y",
            KeyBinding::new("y", CopyLink, ctx),
            "copy article link",
        ),
        (
            "Y",
            KeyBinding::new("shift-y", CopyArticleText, ctx),
            "copy article text",
        ),
        (
            "space",
            KeyBinding::new("space", PageReaderDown, ctx),
            "page down in reader",
        ),
        (
            "⇧space",
            KeyBinding::new("shift-space", PageReaderUp, ctx),
            "page up in reader",
        ),
        (
            "⌘C",
            KeyBinding::new("cmd-c", CopySelection, Some("Reader")),
            "copy reader selection",
        ),
        (
            "Ctrl+C",
            KeyBinding::new("ctrl-c", CopySelection, Some("Reader")),
            "copy reader selection",
        ),
        (
            "⌘A",
            KeyBinding::new("cmd-a", SelectReaderText, Some("Reader")),
            "select reader text",
        ),
        (
            "Ctrl+A",
            KeyBinding::new("ctrl-a", SelectReaderText, Some("Reader")),
            "select reader text",
        ),
        (
            "↵",
            KeyBinding::new("enter", ToggleCommentReplies, Some(COMMENT_REPLIES_CONTEXT)),
            "collapse or expand replies when focused",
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
        (
            "/",
            KeyBinding::new("/", Search, ctx),
            "search titles and feed names",
        ),
        (
            "⌘F",
            KeyBinding::new("cmd-f", Search, active_window),
            "focus search",
        ),
        (
            "Ctrl+F",
            KeyBinding::new("ctrl-f", Search, active_window),
            "focus search",
        ),
        (
            "Esc",
            KeyBinding::new("escape", Dismiss, None),
            "close a dialog, clear search, or return to the list",
        ),
        ("a", KeyBinding::new("a", AddFeed, ctx), "add a feed"),
        (
            "↵",
            KeyBinding::new("enter", FinishSearch, Some(INPUT_CONTEXT)),
            "apply search and return to the list",
        ),
        (",", KeyBinding::new(",", ShowSettings, ctx), "settings"),
        (
            "⌘,",
            KeyBinding::new("cmd-,", ShowSettings, active_window),
            "settings",
        ),
        (
            "?",
            KeyBinding::new("?", ShowHelp, ctx),
            "keyboard shortcuts",
        ),
        (
            "⌘Z",
            KeyBinding::new("cmd-z", UndoMarkRead, ctx),
            "undo mark-scope read",
        ),
        (
            "Ctrl+Z",
            KeyBinding::new("ctrl-z", UndoMarkRead, ctx),
            "undo mark-scope read",
        ),
        (
            "F10",
            KeyBinding::new("f10", ShowWorkspaceMenu, active_window),
            "open the app menu",
        ),
        (
            "⇧F10",
            KeyBinding::new("shift-f10", ShowScopeMenu, ctx),
            "open feed or folder menu",
        ),
        (
            "gm",
            KeyBinding::new("g m", ShowScopeMenu, ctx),
            "open the current scope’s menu",
        ),
        (
            "M",
            KeyBinding::new("shift-m", MarkScopeRead, ctx),
            "mark the current scope read",
        ),
        (
            "↵",
            KeyBinding::new("enter", SubmitDialog, Some(DIALOG_CONTEXT)),
            "submit the current dialog",
        ),
    ]
}

pub fn bind(cx: &mut App) {
    cx.bind_keys(table().into_iter().map(|(_, binding, _)| binding));
}
