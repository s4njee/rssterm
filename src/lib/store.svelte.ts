/**
 * Application state.
 *
 * SQLite is the source of truth. This holds a mirror of the current queries so
 * the UI can render synchronously, and re-reads after any mutation rather than
 * trying to keep derived counts correct by hand. Toggles apply optimistically
 * first so the app feels instant on a local database.
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import * as api from "./api";
import { filterEquals, filterLabel } from "./filter";
import type {
  ArticleFull,
  ArticleListItem,
  Feed,
  Filter,
  Folder,
  ImportReport,
  SyncFinished,
  UnreadSummary,
} from "./types";
import { OPML_EVENTS, SYNC_EVENTS } from "./types";

/** Rows per page. Large enough that paging is rare, small enough to stay snappy. */
const PAGE_SIZE = 200;
/** Typing latency before a search hits the database. */
const SEARCH_DEBOUNCE_MS = 150;
/** Launching only triggers a sync if the last one is at least this old. */
const STARTUP_SYNC_AFTER_S = 5 * 60;

export type VimMode = "NORMAL" | "INSERT";

const UI_KEYS = {
  filter: "activeFilter",
  selected: "selectedArticleId",
} as const;

export class AppStore {
  /* ---- data ---- */
  folders = $state<Folder[]>([]);
  feeds = $state<Feed[]>([]);
  articles = $state<ArticleListItem[]>([]);
  currentArticle = $state<ArticleFull | null>(null);
  summary = $state<UnreadSummary>({ total: 0, starred: 0, saved: 0 });

  /* ---- ui ---- */
  activeFilter = $state<Filter>({ kind: "all" });
  selectedId = $state<number | null>(null);
  searchQuery = $state("");
  searchActive = $state(false);
  helpOpen = $state(false);
  addFeedOpen = $state(false);
  /** Narrow layout only: which screen is showing. */
  narrowView = $state<"list" | "reader">("list");

  /* ---- status ---- */
  syncing = $state(false);
  lastSyncedAt = $state<number | null>(null);
  loadingList = $state(false);
  loadingArticle = $state(false);
  /** Transient one-line message for the status bar. Set it via `notify`. */
  status = $state<string | null>(null);
  /** Ticks so relative timestamps re-render without new data. */
  nowMs = $state(Date.now());

  private hasMore = true;
  private searchTimer: ReturnType<typeof setTimeout> | undefined;
  private statusTimer: ReturnType<typeof setTimeout> | undefined;
  private unlisteners: UnlistenFn[] = [];
  /** Guards against an out-of-order article load overwriting a newer one. */
  private articleRequest = 0;

  /**
   * Shows a one-line message, then restores the status bar's keybind legend.
   *
   * Messages are deliberately transient: the design's status bar always shows
   * the legend, and a failure that matters is already visible for as long as it
   * lasts as a `!` on the feed row itself.
   */
  notify(message: string | null) {
    clearTimeout(this.statusTimer);
    this.status = message;
    if (message === null) return;
    this.statusTimer = setTimeout(() => (this.status = null), 6000);
  }

  /* ---- derived ---- */

  get mode(): VimMode {
    return this.searchActive || this.addFeedOpen ? "INSERT" : "NORMAL";
  }

  get scope(): string {
    return filterLabel(this.activeFilter, this.feeds, this.folders);
  }

  /** 1-based index of the selection, 0 when nothing is selected. */
  get position(): number {
    if (this.selectedId === null) return 0;
    return this.articles.findIndex((a) => a.id === this.selectedId) + 1;
  }

  /** The status bar's `x of N`. N is the current list, not the unread total. */
  get total(): number {
    return this.articles.length;
  }

  /* ---- lifecycle ---- */

  async init() {
    await this.subscribeToSync();
    await this.restoreUiState();
    await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);

    if (this.selectedId !== null) await this.loadCurrentArticle(this.selectedId);

    // Feeds go stale while the app is closed, but a quick relaunch should not
    // re-hit every server — the interval scheduler covers the rest.
    const stale =
      this.lastSyncedAt === null || Date.now() / 1000 - this.lastSyncedAt > STARTUP_SYNC_AFTER_S;
    if (this.feeds.length > 0 && stale) void this.refresh();
  }

  destroy() {
    this.unlisteners.forEach((off) => off());
    this.unlisteners = [];
    clearTimeout(this.searchTimer);
    clearTimeout(this.statusTimer);
  }

  private async subscribeToSync() {
    this.unlisteners.push(
      await listen(SYNC_EVENTS.started, () => {
        this.syncing = true;
      }),
      // Each feed lands as it finishes, so counts tick up during a sync
      // rather than all at once at the end.
      await listen(SYNC_EVENTS.feedUpdated, () => {
        void this.reloadCounts();
      }),
      await listen<SyncFinished>(SYNC_EVENTS.finished, async ({ payload }) => {
        this.syncing = false;
        this.notify(
          payload.feedsFailed > 0
            ? `${payload.feedsFailed} feed${payload.feedsFailed > 1 ? "s" : ""} failed to sync`
            : null,
        );
        // `lastSyncedAt` is deliberately not taken from the event: a run where
        // every feed failed must not report "synced just now". reloadCounts()
        // derives it from the feeds that actually succeeded.
        await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
      }),
      await listen(SYNC_EVENTS.error, () => {
        // Per-feed errors surface on the feed row itself (via last_error);
        // reload so the sidebar shows the `!` without a toast.
        void this.reloadCounts();
      }),

      // OPML import/export is driven by the native File menu, so its results
      // come back as events rather than a command return value.
      await listen<ImportReport>(OPML_EVENTS.imported, async ({ payload }) => {
        const parts = [`imported ${payload.feedsAdded} feed${payload.feedsAdded === 1 ? "" : "s"}`];
        if (payload.feedsSkipped > 0) parts.push(`${payload.feedsSkipped} already subscribed`);
        if (payload.errors.length > 0) parts.push(`${payload.errors.length} failed`);
        this.notify(parts.join(" · "));

        await this.reloadCounts();
        // Imported feeds have no articles until they sync.
        void this.refresh();
      }),
      await listen<string>(OPML_EVENTS.error, ({ payload }) => {
        this.notify(payload);
      }),
    );
  }

  private async restoreUiState() {
    try {
      const [filter, selected] = await Promise.all([
        api.getUiState(UI_KEYS.filter),
        api.getUiState(UI_KEYS.selected),
      ]);
      if (filter) this.activeFilter = JSON.parse(filter) as Filter;
      if (selected) this.selectedId = Number(selected) || null;
    } catch {
      // A corrupt or missing preference must never stop the app from opening.
      this.activeFilter = { kind: "all" };
      this.selectedId = null;
    }
  }

  private persistUiState() {
    void api.setUiState(UI_KEYS.filter, JSON.stringify(this.activeFilter));
    void api.setUiState(UI_KEYS.selected, String(this.selectedId ?? ""));
  }

  /* ---- loading ---- */

  async reloadCounts() {
    const [folders, feeds, summary] = await Promise.all([
      api.listFolders(),
      api.listFeeds(),
      api.unreadSummary(),
    ]);
    this.folders = folders;
    this.feeds = feeds;
    this.summary = summary;

    // The newest successful sync across all feeds drives "synced Nm ago".
    const newest = feeds.reduce<number | null>(
      (max, feed) => (feed.lastSyncedAt && (!max || feed.lastSyncedAt > max) ? feed.lastSyncedAt : max),
      null,
    );
    if (newest !== null) this.lastSyncedAt = newest;
  }

  async loadArticles({ reset }: { reset: boolean }) {
    if (reset) this.hasMore = true;
    else if (!this.hasMore || this.loadingList) return;

    this.loadingList = true;
    try {
      const offset = reset ? 0 : this.articles.length;
      const page = await api.listArticles(this.activeFilter, this.searchQuery, PAGE_SIZE, offset);
      this.articles = reset ? page : [...this.articles, ...page];
      this.hasMore = page.length === PAGE_SIZE;

      // A selection that the new filter or search excludes is no longer real.
      if (this.selectedId !== null && !this.articles.some((a) => a.id === this.selectedId)) {
        if (reset) {
          this.selectedId = null;
          this.currentArticle = null;
        }
      }
    } catch (error) {
      this.notify(api.errorMessage(error));
    } finally {
      this.loadingList = false;
    }
  }

  loadMore() {
    void this.loadArticles({ reset: false });
  }

  private async loadCurrentArticle(id: number) {
    const request = ++this.articleRequest;
    this.loadingArticle = true;
    try {
      const article = await api.getArticle(id);
      // A newer selection won while this was in flight.
      if (request !== this.articleRequest) return;
      this.currentArticle = article;
    } catch (error) {
      if (request === this.articleRequest) {
        this.currentArticle = null;
        this.notify(api.errorMessage(error));
      }
    } finally {
      if (request === this.articleRequest) this.loadingArticle = false;
    }
  }

  /* ---- selection ---- */

  async select(id: number) {
    this.selectedId = id;
    this.narrowView = "reader";
    this.persistUiState();
    await this.loadCurrentArticle(id);
    // Opening an article is what marks it read, per the handoff.
    await this.markRead(id, true);
  }

  /** Moves the selection by `delta` rows, clamped to the list. */
  async move(delta: number) {
    if (this.articles.length === 0) return;
    const current = this.articles.findIndex((a) => a.id === this.selectedId);
    // With nothing selected, `j` starts at the top and `k` at the bottom.
    const next =
      current === -1
        ? delta > 0
          ? 0
          : this.articles.length - 1
        : Math.min(Math.max(current + delta, 0), this.articles.length - 1);

    // Page in more rows before the user hits the bottom of what is loaded.
    if (next >= this.articles.length - 5) this.loadMore();

    await this.select(this.articles[next].id);
  }

  setFilter(filter: Filter) {
    if (filterEquals(filter, this.activeFilter)) return;
    this.activeFilter = filter;
    this.narrowView = "list";
    this.persistUiState();
    void this.loadArticles({ reset: true });
  }

  /* ---- mutations (optimistic, then re-read) ---- */

  /** Applies `patch` to a row in the list and to the reader if it is showing. */
  private patchArticle(id: number, patch: Partial<ArticleListItem & ArticleFull>) {
    this.articles = this.articles.map((a) => (a.id === id ? { ...a, ...patch } : a));
    if (this.currentArticle?.id === id) {
      this.currentArticle = { ...this.currentArticle, ...patch };
    }
  }

  async markRead(id: number, read: boolean) {
    const article = this.articles.find((a) => a.id === id);
    if (article && article.isRead === read) return;

    this.patchArticle(id, { isRead: read });
    try {
      await api.setRead([id], read);
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isRead: !read });
      this.notify(api.errorMessage(error));
    }
  }

  async toggleRead(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articles.find((a) => a.id === id) ?? this.currentArticle;
    if (!article) return;
    await this.markRead(id, !article.isRead);
  }

  async toggleStar(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articles.find((a) => a.id === id) ?? this.currentArticle;
    if (!article) return;

    this.patchArticle(id, { isStarred: !article.isStarred });
    try {
      const starred = await api.toggleStar(id);
      // Trust the backend's answer over the guess.
      this.patchArticle(id, { isStarred: starred });
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isStarred: article.isStarred });
      this.notify(api.errorMessage(error));
    }
  }

  async toggleSaved(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articles.find((a) => a.id === id) ?? this.currentArticle;
    if (!article) return;

    this.patchArticle(id, { isSaved: !article.isSaved });
    try {
      const saved = await api.toggleSaved(id);
      this.patchArticle(id, { isSaved: saved });
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isSaved: article.isSaved });
      this.notify(api.errorMessage(error));
    }
  }

  async openCurrent() {
    const url = this.currentArticle?.url;
    if (!url) {
      this.notify("this article has no link");
      return;
    }
    await this.openUrl(url);
  }

  async openUrl(url: string) {
    try {
      await api.openInBrowser(url);
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  /* ---- search ---- */

  setSearch(query: string) {
    this.searchQuery = query;
    clearTimeout(this.searchTimer);
    this.searchTimer = setTimeout(() => void this.loadArticles({ reset: true }), SEARCH_DEBOUNCE_MS);
  }

  focusSearch() {
    this.searchActive = true;
  }

  blurSearch() {
    this.searchActive = false;
  }

  clearSearch() {
    this.searchActive = false;
    if (!this.searchQuery) return;
    this.searchQuery = "";
    clearTimeout(this.searchTimer);
    void this.loadArticles({ reset: true });
  }

  /* ---- feeds ---- */

  async toggleFolder(id: number) {
    const folder = this.folders.find((f) => f.id === id);
    if (!folder) return;
    const collapsed = !folder.collapsed;
    this.folders = this.folders.map((f) => (f.id === id ? { ...f, collapsed } : f));
    try {
      await api.setFolderCollapsed(id, collapsed);
    } catch (error) {
      this.folders = this.folders.map((f) => (f.id === id ? { ...f, collapsed: !collapsed } : f));
      this.notify(api.errorMessage(error));
    }
  }

  async refresh() {
    try {
      await api.refreshAll();
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  /** Subscribes and selects the new feed. Throws so the modal can show why. */
  async addFeed(url: string, folderId: number | null): Promise<Feed> {
    const feed = await api.addFeed(url, folderId);
    await this.reloadCounts();
    this.setFilter({ kind: "feed", id: feed.id });
    return feed;
  }

  async removeFeed(id: number) {
    try {
      await api.removeFeed(id);
      // The list may have been showing the feed we just deleted.
      if (filterEquals(this.activeFilter, { kind: "feed", id })) {
        this.activeFilter = { kind: "all" };
      }
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  async renameFeed(id: number, title: string) {
    try {
      await api.renameFeed(id, title);
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  async moveFeed(id: number, folderId: number | null) {
    try {
      await api.moveFeed(id, folderId);
      await this.reloadCounts();
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  async createFolder(name: string): Promise<number> {
    const id = await api.createFolder(name);
    await this.reloadCounts();
    return id;
  }

  async renameFolder(id: number, name: string) {
    try {
      await api.renameFolder(id, name);
      await this.reloadCounts();
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }

  /** Deletes the folder. Its feeds survive as uncategorized. */
  async deleteFolder(id: number) {
    try {
      await api.deleteFolder(id);
      if (filterEquals(this.activeFilter, { kind: "folder", id })) {
        this.activeFilter = { kind: "all" };
      }
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.notify(api.errorMessage(error));
    }
  }
}
