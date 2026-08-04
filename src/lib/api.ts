/**
 * Typed wrappers over the Tauri commands in `src-tauri/src/commands.rs`.
 * Nothing else in the frontend should call `invoke` directly.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  ArticleFull,
  ArticleListItem,
  Feed,
  Filter,
  Folder,
  HnCommentsResponse,
  ImportReport,
  Settings,
  SettingsSaved,
  UnreadSummary,
} from "./types";

/** The shape `AppError` serializes to. */
export interface ApiError {
  kind:
    | "db"
    | "network"
    | "parse"
    | "noFeedFound"
    | "invalidUrl"
    | "duplicateFeed"
    | "notFound"
    | "other";
  message: string;
}

/** Narrows a caught value to an `ApiError`, i.e. a failure that came from Rust. */
export function isApiError(value: unknown): value is ApiError {
  return typeof value === "object" && value !== null && "kind" in value && "message" in value;
}

/** Human-readable text for an unknown thrown value. */
export function errorMessage(error: unknown): string {
  if (isApiError(error)) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
}

/* ---- reads ---- */

/**
 * Every folder in sidebar order, each carrying its own unread count. Feeds
 * without a folder are not represented here — they sit at the top level.
 */
export const listFolders = () => invoke<Folder[]>("list_folders");

/**
 * Every feed in sidebar order regardless of folder, each with its unread count.
 * The sidebar groups them by `folderId` itself, so one call draws the tree.
 */
export const listFeeds = () => invoke<Feed[]>("list_feeds");

/** The all/starred/saved totals for the top bar. Counted in SQL, not here. */
export const unreadSummary = () => invoke<UnreadSummary>("unread_summary");

/**
 * One page of the list pane, newest first.
 *
 * `keepId` pins one article into the results even under `unreadOnly`: opening an
 * article marks it read, so without it the row being read vanishes on the next
 * reload, taking the reader pane and the user's place in the list with it.
 *
 * An empty `search` is sent as null rather than an empty match. `limit` is
 * clamped in Rust, so a runaway page size cannot serialize the whole database.
 */
export const listArticles = (
  filter: Filter,
  search: string,
  unreadOnly: boolean,
  keepId: number | null,
  limit: number,
  offset: number,
) =>
  invoke<ArticleListItem[]>("list_articles", {
    filter,
    search: search.trim() || null,
    unreadOnly,
    keepId,
    limit,
    offset,
  });

/**
 * Total rows matching the same query, for the status bar's `x of N`.
 *
 * @returns every matching row, not the number currently loaded — pass the same
 * arguments as the `listArticles` call it describes, `keepId` included, or the
 * count and the rows will disagree.
 */
export const countArticles = (
  filter: Filter,
  search: string,
  unreadOnly: boolean,
  keepId: number | null,
) =>
  invoke<number>("count_articles", {
    filter,
    search: search.trim() || null,
    unreadOnly,
    keepId,
  });

/**
 * The full article for the reader pane, body included. Rejects with a `notFound`
 * error when the id has since been removed or pruned.
 */
export const getArticle = (id: number) => invoke<ArticleFull>("get_article", { id });

/**
 * Fetches HN comments on demand for an article. Returns null if the article
 * is not an HN article or has no comments.
 */
export const fetchHnComments = (articleId: number) =>
  invoke<HnCommentsResponse | null>("fetch_hn_comments", { articleId });

/* ---- article state ---- */

/** Sets the read flag on a batch of articles in one round trip. */
export const setRead = (ids: number[], read: boolean) => invoke<void>("set_read", { ids, read });

/**
 * Marks everything matching `filter` read — the `M` binding.
 *
 * Scoped by filter alone, so it ignores the active search and `unreadOnly`: it
 * clears the whole feed or folder, not just the rows on screen.
 *
 * @returns how many articles actually changed, so the UI can say nothing
 * happened rather than implying it did.
 */
export const markFilterRead = (filter: Filter) => invoke<number>("mark_filter_read", { filter });

/** Returns the new starred state. */
export const toggleStar = (id: number) => invoke<boolean>("toggle_star", { id });

/** Returns the new saved state. */
export const toggleSaved = (id: number) => invoke<boolean>("toggle_saved", { id });

/* ---- feeds & folders ---- */

/**
 * Subscribes to a feed and fetches it once, so it has articles straight away.
 *
 * Unlike every other call here this one hits the network before it returns.
 *
 * @param url either a feed URL or an ordinary site URL — a site is fetched and
 * its advertised feed discovered, so the user can paste the address bar
 * @param folderId null leaves the feed uncategorized at the top level
 * @returns the stored feed. Rejects with `duplicateFeed` if the discovered URL
 * is already subscribed, and `noFeedFound` when a site advertises none.
 */
export const addFeed = (url: string, folderId: number | null) =>
  invoke<Feed>("add_feed", { url, folderId });

/**
 * Unsubscribes, deleting the feed's articles with it — starred and saved ones
 * included. There is no orphan store, so this cannot be undone.
 */
export const removeFeed = (id: number) => invoke<void>("remove_feed", { id });

/** Sets a local title for a feed. A later sync will not overwrite it. */
export const renameFeed = (id: number, title: string) => invoke<void>("rename_feed", { id, title });

/** Moves a feed to another folder; null takes it out of folders entirely. */
export const moveFeed = (id: number, folderId: number | null) =>
  invoke<void>("move_feed", { id, folderId });

/**
 * Creates a folder, or returns the existing one whose name matches
 * case-insensitively — so importing twice cannot leave `News` beside `news`.
 *
 * @returns the folder id in either case. Rejects if `name` is blank once trimmed.
 */
export const createFolder = (name: string) => invoke<number>("create_folder", { name });

/** Persists the sidebar's fold state, so the tree looks the same next launch. */
export const setFolderCollapsed = (id: number, collapsed: boolean) =>
  invoke<void>("set_folder_collapsed", { id, collapsed });

/**
 * Renames a folder. Unlike `createFolder` this does not merge with a folder of
 * the same name, so two folders can end up sharing one.
 */
export const renameFolder = (id: number, name: string) =>
  invoke<void>("rename_folder", { id, name });

/**
 * Deletes a folder only. Its feeds survive and become uncategorized, so this is
 * not a way to unsubscribe from anything.
 */
export const deleteFolder = (id: number) => invoke<void>("delete_folder", { id });

/* ---- sync ---- */

/**
 * Starts a refresh of every feed.
 *
 * Resolves as soon as the sync has *started*, not when it finishes — progress
 * arrives on the `sync:*` events (see `SYNC_EVENTS`), so the UI is never blocked
 * on the network. A second call while one is in flight is a no-op.
 *
 * This is always the user asking, so it overrides per-feed backoff and tries
 * feeds the scheduled sync would have skipped.
 */
export const refreshAll = () => invoke<void>("refresh_all");

/**
 * Refreshes one feed, ignoring any backoff — this is the user asking.
 *
 * Like `refreshAll` it resolves once the sync starts, with the outcome arriving
 * on the `sync:*` events. It skips the whole-run guard, so a single failing feed
 * can be retried while a full sync is still running.
 */
export const refreshFeed = (id: number) => invoke<void>("refresh_feed", { id });

/* ---- opml ---- */

/**
 * Imports subscriptions from the OPML file at `path`.
 *
 * Feeds are stored without being fetched — 200 subscriptions must not mean 200
 * network round-trips — so they fill in on the next refresh. Feeds already
 * subscribed are counted as skipped rather than failing the import, which is
 * what makes re-importing the same file safe. Per-feed failures land in the
 * report's `errors`; only an unreadable or malformed file rejects.
 *
 * The File menu is the usual entry point (see `OPML_EVENTS`); this exists so the
 * frontend can drive an import itself.
 */
export const importOpml = (path: string) => invoke<ImportReport>("import_opml", { path });

/** @returns the OPML 2.0 document as a string — writing it to disk is the caller's. */
export const exportOpml = () => invoke<string>("export_opml");

/* ---- settings ---- */

/** The stored settings, or the defaults when nothing has been saved yet. */
export const getSettings = () => invoke<Settings>("get_settings");

/**
 * Saves and applies retention immediately; reports what was actually stored.
 *
 * Applying retention on save can DELETE read articles there and then, which is
 * why the result carries a `pruned` count for the UI to report rather than
 * removing things silently. Values outside the offered choices are clamped, so
 * the returned `settings` may differ from what was sent — render those, not the
 * input.
 */
export const setSettings = (settings: Settings) =>
  invoke<SettingsSaved>("set_settings", { settings });

/* ---- misc ---- */

/**
 * Opens a URL in the user's default browser.
 *
 * Rejects with `invalidUrl` for anything that is not http(s): article links are
 * third-party data, and a `file://` or custom-scheme link out of a feed must not
 * be able to launch arbitrary local handlers.
 */
export const openInBrowser = (url: string) => invoke<void>("open_in_browser", { url });

/**
 * Reads a persisted scrap of UI state (selected filter, pane widths…) from the
 * key/value table, so layout survives a restart.
 *
 * @returns null when the key has never been written.
 */
export const getUiState = (key: string) => invoke<string | null>("get_ui_state", { key });

/** Writes a UI-state value, replacing any previous one for that key. */
export const setUiState = (key: string, value: string) =>
  invoke<void>("set_ui_state", { key, value });
