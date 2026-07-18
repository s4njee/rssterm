/**
 * The global keyboard map (tasks.md E7.1). One window-level listener rather
 * than per-component handlers, so bindings work no matter what has focus.
 */
import type { AppStore } from "./store.svelte";

/** True when the event targets somewhere the user is typing. */
function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT" ||
    target.isContentEditable
  );
}

/**
 * Pages the reader pane.
 *
 * j/k own list navigation, so without this the one thing the app exists for —
 * reading — is the only thing that needs the mouse.
 *
 * The element is found by attribute rather than passed in: both layouts render
 * their own reader, and threading a ref through the store to satisfy one
 * keybinding costs more than this lookup does.
 */
function pageReader(fraction: number): boolean {
  const reader = document.querySelector<HTMLElement>("[data-reader-scroll]");
  if (!reader) return false;
  // Overlap slightly so the line you stopped on is still on screen.
  reader.scrollBy({ top: reader.clientHeight * fraction * 0.9, behavior: "instant" });
  return true;
}

/**
 * Installs the key map. Returns a teardown function.
 */
export function installKeyboard(store: AppStore): () => void {
  function handle(event: KeyboardEvent) {
    // Never swallow a system/browser shortcut (⌘C, ⌘Q, ⌘R…).
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    // While typing, Escape is the only binding that applies — everything else
    // is text the user meant to enter.
    if (isTextEntry(event.target) || store.mode === "INSERT") {
      if (event.key === "Escape") {
        event.preventDefault();
        store.clearSearch();
        store.addFeedOpen = false;
        store.settingsOpen = false;
        store.prompt = null;
        (event.target as HTMLElement)?.blur?.();
      }
      return;
    }

    // Overlays consume the keyboard until dismissed, so `?` cannot stack help
    // on top of the add-feed prompt.
    if (store.helpOpen) {
      if (event.key === "Escape" || event.key === "?" || event.key === "q") {
        event.preventDefault();
        store.helpOpen = false;
      }
      return;
    }

    switch (event.key) {
      case "j":
      case "ArrowDown":
        event.preventDefault();
        void store.move(1);
        break;

      case "k":
      case "ArrowUp":
        event.preventDefault();
        void store.move(-1);
        break;

      case "Enter":
        event.preventDefault();
        // Enter re-opens the selection in the narrow layout's reader.
        if (store.selectedId !== null) void store.select(store.selectedId);
        break;

      case "o":
        event.preventDefault();
        void store.openCurrent();
        break;

      case "s":
        event.preventDefault();
        void store.toggleStar();
        break;

      case "m":
        event.preventDefault();
        void store.toggleRead();
        break;

      case "M":
        // Shifted: this clears the whole feed, not the rows on screen, so it
        // should not sit one fumbled keystroke away from `m`.
        event.preventDefault();
        void store.markScopeRead();
        break;

      case "d":
        event.preventDefault();
        void store.toggleSaved();
        break;

      case "u":
        event.preventDefault();
        store.toggleUnreadOnly();
        break;

      case " ":
        // Space pages the reader, shift+space pages back — the convention
        // every browser and pager already trained everyone on.
        if (pageReader(event.shiftKey ? -1 : 1)) event.preventDefault();
        break;

      case "r":
        event.preventDefault();
        void store.refresh();
        break;

      case "a":
        event.preventDefault();
        store.addFeedOpen = true;
        break;

      case ",":
        // Mirrors the app menu's ⌘, — this is the terminal-side door.
        event.preventDefault();
        store.settingsOpen = true;
        break;

      case "/":
        // Without this the webview's own quick-find can steal the key.
        event.preventDefault();
        store.focusSearch();
        break;

      case "?":
        event.preventDefault();
        store.helpOpen = true;
        break;

      case "Escape":
        event.preventDefault();
        if (store.searchQuery) store.clearSearch();
        else if (store.narrowView === "reader") store.narrowView = "list";
        break;

      case "g":
        // Bare `g` goes to the top, which makes vim's `gg` work for free: the
        // second press re-selects the same row. A chord state machine would buy
        // no behaviour, only the ability to reject a lone `g`.
        event.preventDefault();
        if (store.articles.length) void store.select(store.articles[0].id);
        break;

      case "G":
        event.preventDefault();
        if (store.articles.length) void store.select(store.articles[store.articles.length - 1].id);
        break;
    }
  }

  window.addEventListener("keydown", handle);
  return () => window.removeEventListener("keydown", handle);
}

/** Every binding, for the `?` overlay. The status bar shows a subset. */
export const KEYMAP: Array<{ key: string; label: string }> = [
  { key: "j / ↓", label: "next article" },
  { key: "k / ↑", label: "previous article" },
  { key: "gg / G", label: "first / last article" },
  { key: "enter", label: "open in reader" },
  { key: "space", label: "page down (shift: up)" },
  { key: "o", label: "open in browser" },
  { key: "s", label: "star" },
  { key: "d", label: "save for later" },
  { key: "m", label: "mark read / unread" },
  // Named for the scope it clears, not the rows on screen: it ignores search.
  { key: "M", label: "mark feed read" },
  { key: "u", label: "show unread only" },
  { key: "r", label: "refresh feeds" },
  { key: "a", label: "add feed" },
  { key: ",", label: "settings" },
  { key: "/", label: "search" },
  { key: "esc", label: "clear search / back" },
  { key: "?", label: "toggle this help" },
];
