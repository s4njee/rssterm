/**
 * Mirrors the serde models the backend sends over IPC. Rust serializes with
 * `rename_all = "camelCase"`; keep both sides in sync when either changes.
 *
 * Most of these live in `crates/rss-core/src/models.rs`. The exceptions are
 * `Settings` (`settings.rs`) and `SettingsSaved` (`commands.rs`), which are
 * shaped by the command that returns them rather than by the data model.
 *
 * Type names match their Rust counterparts exactly, so that grepping one side
 * finds the other.
 */

/** Which articles the list pane is showing. Matches the Rust `Filter` enum
 *  (serde internally tagged on `kind`). */
export type Filter =
  | { kind: "all" }
  | { kind: "starred" }
  | { kind: "saved" }
  | { kind: "feed"; id: number }
  | { kind: "folder"; id: number };

/** A sidebar folder. Deleting one leaves its feeds uncategorized, not deleted. */
export interface Folder {
  id: number;
  name: string;
  collapsed: boolean;
  sortOrder: number;
  /** Unread across every feed in the folder. */
  unreadCount: number;
}

/** A subscription. `folderId` is null for feeds at the uncategorized top level. */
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

/**
 * User settings. Mirrors `crates/rss-core/src/settings.rs`.
 *
 * Two knobs on purpose — see that file for the bar a third has to clear.
 */
export interface Settings {
  /** Minutes between background syncs. 0 = only when asked. */
  syncIntervalMinutes: number;
  /** Days to keep a read article. 0 = keep everything. */
  retentionDays: number;
}

/** The result of saving: what was stored, and what it deleted. */
export interface SettingsSaved {
  /** May differ from what was sent — the backend clamps to known choices. */
  settings: Settings;
  pruned: number;
}

/**
 * What an OPML import did. `feedsSkipped` counts feeds already subscribed —
 * normal when re-importing, not a failure. `errors` holds per-feed problems the
 * import carried on past.
 */
export interface ImportReport {
  feedsAdded: number;
  feedsSkipped: number;
  foldersCreated: number;
  errors: string[];
}

/* ---- Sync events (backend -> frontend) ---- */

/** Payload of `sync:feed-updated`, emitted once per feed as a sync progresses. */
export interface SyncFeedUpdated {
  feedId: number;
  /** Articles inserted by this sync, not the feed's total unread. */
  newCount: number;
}

/** Payload of `sync:finished`. Sent once per run, whatever the feeds did. */
export interface SyncFinished {
  /** Unix seconds. */
  syncedAt: number;
  feedsSynced: number;
  feedsFailed: number;
}

/**
 * Payload of `sync:error`. One failing feed does not abort the run, so several
 * of these can arrive before `sync:finished`.
 */
export interface SyncErrorEvent {
  /** Null when the failure is not specific to one feed. */
  feedId: number | null;
  message: string;
}

/**
 * Names of the sync events the backend emits. The core sends `SyncEvent`s
 * (`crates/rss-core/src/models.rs`); `src-tauri/src/lib.rs` emits them under the
 * names in its `events` module — change both sides together. Payloads are `SyncFeedUpdated`, `SyncFinished` and `SyncErrorEvent`;
 * `started` carries none.
 */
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

/**
 * A pending `$ <command>` prompt — a rename, or a destructive confirmation.
 *
 * Omit `initialValue` for a confirm-only prompt; supplying it (even as `""`)
 * shows a text field and makes the confirm button require a non-blank value.
 */
export interface PromptRequest {
  /** The command shown after the `$`, e.g. `rename` or `unsubscribe`. */
  command: string;
  /** What is being acted on, shown beside the command. */
  subject: string;
  /** Present for prompts that collect text; absent for a plain confirmation. */
  initialValue?: string;
  /** Spelled-out consequence, for anything irreversible. */
  warning?: string;
  confirmLabel: string;
  /** Colours the confirm button as destructive. */
  danger?: boolean;
  onConfirm: (value: string) => void;
}

/** The app menu's Settings… item (⌘,) asks the frontend to open the prompt. */
export const SETTINGS_EVENTS = {
  open: "settings:open",
} as const;

/** The choices the backend accepts; anything else is clamped. Keep in sync
 *  with `SYNC_INTERVAL_CHOICES` / `RETENTION_CHOICES` in settings.rs. */
export const SYNC_INTERVAL_CHOICES: Array<{ value: number; label: string }> = [
  { value: 5, label: "5m" },
  { value: 15, label: "15m" },
  { value: 30, label: "30m" },
  { value: 60, label: "1h" },
  { value: 180, label: "3h" },
  { value: 0, label: "manual only" },
];

/** The retention values the backend accepts; anything else is clamped. Keep in
 *  sync with `RETENTION_CHOICES` in settings.rs. Saving a shorter one deletes
 *  read articles immediately — see `setSettings`. */
export const RETENTION_CHOICES: Array<{ value: number; label: string }> = [
  { value: 30, label: "30d" },
  { value: 90, label: "90d" },
  { value: 365, label: "1y" },
  { value: 0, label: "forever" },
];

/* ---- HN comments (on-demand) ---- */

/** A single HN comment. Mirrors `HnComment` in `crates/rss-core/src/sync/hn.rs`. */
export interface HnComment {
  author: string;
  /** Sanitized HTML. */
  textHtml: string;
  timeAgo: string;
  replyCount: number;
  children: HnComment[];
}

/** Response from the on-demand HN comment fetch. */
export interface HnCommentsResponse {
  total: number;
  comments: HnComment[];
  hnUrl: string;
}
