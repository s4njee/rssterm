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

      case "d":
        event.preventDefault();
        void store.toggleSaved();
        break;

      case "r":
        event.preventDefault();
        void store.refresh();
        break;

      case "a":
        event.preventDefault();
        store.addFeedOpen = true;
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
        // Vim's `gg` is a chord; a bare `g` jumping to the top is close enough
        // for a list this shallow and avoids a chord state machine.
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

/** The bindings, for the `?` overlay and the status bar legend. */
export const KEYMAP: Array<{ key: string; label: string }> = [
  { key: "j / ↓", label: "next article" },
  { key: "k / ↑", label: "previous article" },
  { key: "g / G", label: "first / last article" },
  { key: "enter", label: "open in reader" },
  { key: "o", label: "open in browser" },
  { key: "s", label: "star" },
  { key: "m", label: "mark read / unread" },
  { key: "d", label: "save for later" },
  { key: "r", label: "refresh feeds" },
  { key: "a", label: "add feed" },
  { key: "/", label: "search" },
  { key: "esc", label: "clear search / back" },
  { key: "?", label: "toggle this help" },
];
