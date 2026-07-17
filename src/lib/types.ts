/**
 * Mirrors the serde models in `src-tauri/src/models.rs`. Rust serializes with
 * `rename_all = "camelCase"`; keep both sides in sync when either changes.
 */

/** Which articles the list pane is showing. Matches the Rust `Filter` enum
 *  (serde internally tagged on `kind`). */
export type Filter =
  | { kind: "all" }
  | { kind: "starred" }
  | { kind: "saved" }
  | { kind: "feed"; id: number }
  | { kind: "folder"; id: number };

export interface Folder {
  id: number;
  name: string;
  collapsed: boolean;
  sortOrder: number;
  /** Unread across every feed in the folder. */
  unreadCount: number;
}

export interface Feed {
  id: number;
  folderId: number | null;
  title: string;
  feedUrl: string;
  siteUrl: string | null;
  /** Unix seconds; null until the feed has synced at least once. */
  lastSyncedAt: number | null;
  /** Last sync failure, cleared on the next success. */
  lastError: string | null;
  sortOrder: number;
  unreadCount: number;
}

/** Row shape for the list pane — deliberately excludes the article body. */
export interface ArticleListItem {
  id: number;
  feedId: number;
  feedTitle: string;
  title: string;
  /** Unix seconds. */
  publishedAt: number | null;
  isRead: boolean;
  isStarred: boolean;
  isSaved: boolean;
}

/** Full article for the reader pane. */
export interface ArticleFull {
  id: number;
  feedId: number;
  feedTitle: string;
  folderName: string | null;
  title: string;
  url: string | null;
  author: string | null;
  publishedAt: number | null;
  /** Sanitized in Rust (ammonia) before it ever reaches the webview. */
  contentHtml: string | null;
  summary: string | null;
  isRead: boolean;
  isStarred: boolean;
  isSaved: boolean;
}

/**
 * Counts for the top bar filters and status bar. Derived in SQL, never counted
 * client-side. Per-feed and per-folder counts live on `Feed`/`Folder` — one
 * source per number, so the sidebar and top bar cannot disagree.
 */
export interface UnreadSummary {
  /** Total unread across all feeds. */
  total: number;
  /** Total starred (not unread-starred). */
  starred: number;
  /** Total saved for later. */
  saved: number;
}

export interface ImportReport {
  feedsAdded: number;
  feedsSkipped: number;
  foldersCreated: number;
  errors: string[];
}

/* ---- Sync events (backend -> frontend) ---- */

export interface SyncFeedUpdated {
  feedId: number;
  newCount: number;
}

export interface SyncFinished {
  /** Unix seconds. */
  syncedAt: number;
  feedsSynced: number;
  feedsFailed: number;
}

export interface SyncError {
  feedId: number | null;
  message: string;
}

export const SYNC_EVENTS = {
  started: "sync:started",
  feedUpdated: "sync:feed-updated",
  finished: "sync:finished",
  error: "sync:error",
} as const;

/** Emitted by the native File menu. See `src-tauri/src/menu.rs`. */
export const OPML_EVENTS = {
  imported: "opml:imported",
  error: "opml:error",
} as const;
