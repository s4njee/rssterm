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
  PromptRequest,
  Settings,
  SyncFinished,
  UnreadSummary,
} from "./types";
import { OPML_EVENTS, SETTINGS_EVENTS, SYNC_EVENTS } from "./types";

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
  unreadOnly: "unreadOnly",
} as const;

export class AppStore {
  /* ---- data ---- */
  folders = $state<Folder[]>([]);
  feeds = $state<Feed[]>([]);
  /** The loaded page(s) of the current query, not the whole match — see `total`. */
  articles = $state<ArticleListItem[]>([]);
  /** The selected article with its body, fetched separately from the list row. */
  currentArticle = $state<ArticleFull | null>(null);
  /** Sidebar counts for the three built-in scopes, refreshed by `reloadCounts`. */
  summary = $state<UnreadSummary>({ total: 0, starred: 0, saved: 0 });

  /* ---- ui ---- */
  activeFilter = $state<Filter>({ kind: "all" });
  /** Survives restarts via `ui_state`, so relaunching reopens the same article. */
  selectedId = $state<number | null>(null);
  /** The text being searched. Debounced into a query by `setSearch`. */
  searchQuery = $state("");
  /** Whether the search box has focus, which is what puts vim into INSERT. */
  searchActive = $state(false);
  helpOpen = $state(false);
  addFeedOpen = $state(false);
  settingsOpen = $state(false);
  settings = $state<Settings>({ syncIntervalMinutes: 15, retentionDays: 90 });
  /**
   * A pending rename or destructive confirmation, or null.
   *
   * Lives here rather than in the component so `mode` and the key map can see
   * that a modal owns the keyboard — otherwise `j`/`d`/`r` would still act on
   * the list behind a confirmation asking whether to delete a feed.
   */
  prompt = $state<PromptRequest | null>(null);
  /** The list header's `--unread` flag: hide articles already read. */
  unreadOnly = $state(false);
  /** Narrow layout only: which screen is showing. */
  narrowView = $state<"list" | "reader">("list");

  /* ---- status ---- */
  /** True between the `sync:started` and `sync:finished` events. */
  syncing = $state(false);
  /**
   * Newest successful per-feed sync, in epoch *seconds* — not milliseconds like
   * `nowMs`. Derived in `reloadCounts` from feeds that actually succeeded, so a
   * run where everything failed cannot claim "synced just now".
   */
  lastSyncedAt = $state<number | null>(null);
  loadingList = $state(false);
  loadingArticle = $state(false);
  /**
   * Rows matching the current list, which is not `articles.length` — that is
   * only the loaded page. The status bar's `x of N` would otherwise claim a
   * 2,500-article feed holds 200.
   */
  total = $state(0);
  /** Transient one-line message for the status bar. Set it via `notify`. */
  status = $state<string | null>(null);
  /** Whether `status` is a failure. Colour lies otherwise: a red "marked 10
   *  read" reads as an error report. */
  statusIsError = $state(false);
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
  notify(message: string | null, { isError = false } = {}) {
    clearTimeout(this.statusTimer);
    this.status = message;
    this.statusIsError = isError;
    if (message === null) return;
    this.statusTimer = setTimeout(() => (this.status = null), 6000);
  }

  /** Shorthand for the many `catch` blocks that all do the same thing. */
  private fail(error: unknown) {
    this.notify(api.errorMessage(error), { isError: true });
  }

  /**
   * Finds a loaded article by id, in the list or the reader.
   *
   * The reader is checked second and only when its id matches: an article can
   * be open while absent from the list (the pinned `keepId` row, or a stale
   * page), and the toggles derive the new value from what this returns — so
   * falling back to whatever happens to be open would flip the wrong article.
   *
   * Returns null when the id is not loaded anywhere, which the callers treat
   * as "do nothing" rather than an error.
   */
  private articleById(id: number): ArticleListItem | ArticleFull | null {
    return (
      this.articles.find((a) => a.id === id) ??
      (this.currentArticle?.id === id ? this.currentArticle : null)
    );
  }

  /* ---- derived ---- */

  /**
   * The vim mode shown in the status bar.
   *
   * INSERT whenever something is taking raw keystrokes — search or either
   * prompt — which is also the signal for the key handler to stop treating
   * letters as commands.
   */
  get mode(): VimMode {
    return this.searchActive || this.addFeedOpen || this.settingsOpen || this.prompt !== null
      ? "INSERT"
      : "NORMAL";
  }

  /** Human-readable name of the active filter, e.g. a feed or folder title. */
  get scope(): string {
    return filterLabel(this.activeFilter, this.feeds, this.folders);
  }

  /** 1-based index of the selection, 0 when nothing is selected. */
  get position(): number {
    if (this.selectedId === null) return 0;
    return this.articles.findIndex((a) => a.id === this.selectedId) + 1;
  }

  /* ---- lifecycle ---- */

  /**
   * Brings the store up: event listeners, restored ui state, then first paint.
   *
   * Ends by kicking off a sync only if the last one is old enough, so a quick
   * relaunch does not re-hit every server. Each load reports its own failures
   * to the status bar, so a bad read leaves the app open and usable rather than
   * failing to start.
   */
  async init() {
    await this.subscribeToSync();
    await this.restoreUiState();
    await Promise.all([
      this.loadSettings(),
      this.reloadCounts(),
      this.loadArticles({ reset: true }),
    ]);

    if (this.selectedId !== null) await this.loadCurrentArticle(this.selectedId);

    // Feeds go stale while the app is closed, but a quick relaunch should not
    // re-hit every server — the interval scheduler covers the rest.
    const stale =
      this.lastSyncedAt === null || Date.now() / 1000 - this.lastSyncedAt > STARTUP_SYNC_AFTER_S;
    if (this.feeds.length > 0 && stale) void this.refresh();
  }

  /**
   * Tears the store down. Must be called, or the app leaks.
   *
   * The Tauri event listeners outlive the component that created the store, so
   * skipping this leaves a dead store handling sync events and re-querying.
   */
  destroy() {
    this.unlisteners.forEach((off) => off());
    this.unlisteners = [];
    clearTimeout(this.searchTimer);
    clearTimeout(this.statusTimer);
  }

  /**
   * Wires up every backend event the store reacts to.
   *
   * Sync, OPML and the native Settings… menu item all push rather than being
   * polled, so the store has to be listening before the first load.
   */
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
          { isError: payload.feedsFailed > 0 },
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
        this.notify(payload, { isError: true });
      }),

      // The app menu's Settings… (⌘,) — `,` in the app does the same thing.
      await listen(SETTINGS_EVENTS.open, () => {
        this.settingsOpen = true;
      }),
    );
  }

  /**
   * Reloads filter, selection and `--unread` from the `ui_state` table.
   *
   * Never throws: a corrupt or missing preference falls back to its own default
   * rather than stopping the app from opening.
   *
   * Each preference is restored independently. Sharing one try/catch meant a
   * single unreadable row reset all three, so a corrupt filter would silently
   * take the selection and `--unread` down with it.
   */
  private async restoreUiState() {
    const read = async (key: string): Promise<string | null> => {
      try {
        return await api.getUiState(key);
      } catch {
        return null;
      }
    };

    const [filter, selected, unreadOnly] = await Promise.all([
      read(UI_KEYS.filter),
      read(UI_KEYS.selected),
      read(UI_KEYS.unreadOnly),
    ]);

    if (filter) {
      try {
        this.activeFilter = JSON.parse(filter) as Filter;
      } catch {
        this.activeFilter = { kind: "all" };
      }
    }
    if (selected) this.selectedId = Number(selected) || null;
    this.unreadOnly = unreadOnly === "true";
  }

  /**
   * Writes filter, selection and `--unread` back to `ui_state`.
   *
   * Fire-and-forget: losing a preference write is not worth interrupting the
   * user for, so failures are neither awaited nor reported.
   */
  private persistUiState() {
    void api.setUiState(UI_KEYS.filter, JSON.stringify(this.activeFilter));
    void api.setUiState(UI_KEYS.selected, String(this.selectedId ?? ""));
    void api.setUiState(UI_KEYS.unreadOnly, String(this.unreadOnly));
  }

  /* ---- loading ---- */

  /**
   * Re-reads the sidebar: folders, feeds and the unread summary.
   *
   * The store never adjusts counts by hand after a mutation, it calls this — a
   * hand-maintained count drifts, a re-read cannot. Also refreshes
   * `lastSyncedAt` from the feeds that actually synced.
   *
   * Reports failures to the status bar rather than throwing: most callers are
   * sync event listeners that `void` it, where a rejection would surface as an
   * unhandled promise and tell the user nothing.
   */
  async reloadCounts() {
    try {
      const [folders, feeds, summary] = await Promise.all([
        api.listFolders(),
        api.listFeeds(),
        api.unreadSummary(),
      ]);
      this.folders = folders;
      this.feeds = feeds;
      this.summary = summary;

      // The newest successful sync across all feeds drives "synced Nm ago".
      // Assigned unconditionally, including null: unsubscribing from the last
      // feed should stop the top bar reporting a sync that nothing remembers.
      this.lastSyncedAt = feeds.reduce<number | null>(
        (max, feed) =>
          feed.lastSyncedAt && (!max || feed.lastSyncedAt > max) ? feed.lastSyncedAt : max,
        null,
      );
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Loads the article list for the current filter, search and `--unread`.
   *
   * `reset` starts from the top and replaces the list — for a changed query.
   * Otherwise it appends the next page, and does nothing if a load is already
   * running or the last page came back short. Only a reset re-counts `total`,
   * since paging in more rows cannot change how many rows match.
   *
   * A reset also drops the selection if the new query excludes it. Reports
   * failures via the status bar rather than throwing.
   */
  async loadArticles({ reset }: { reset: boolean }) {
    if (reset) this.hasMore = true;
    else if (!this.hasMore || this.loadingList) return;

    this.loadingList = true;
    try {
      const offset = reset ? 0 : this.articles.length;
      // Opening an article marks it read, so under `--unread` it would drop out
      // from under the reader on the next reload. Pin it until the user moves on.
      const keepId = this.unreadOnly ? this.selectedId : null;
      const page = await api.listArticles(
        this.activeFilter,
        this.searchQuery,
        this.unreadOnly,
        keepId,
        PAGE_SIZE,
        offset,
      );
      this.articles = reset ? page : [...this.articles, ...page];
      this.hasMore = page.length === PAGE_SIZE;

      // Only the query determines the count, so paging in more rows cannot
      // change it — re-count only when the query itself changed.
      if (reset) {
        this.total = await api.countArticles(
          this.activeFilter,
          this.searchQuery,
          this.unreadOnly,
          keepId,
        );
      }

      // A selection the new query excludes is no longer real. Only on reset:
      // while paging, a row that is not loaded yet is usually just further down.
      if (
        reset &&
        this.selectedId !== null &&
        !this.articles.some((a) => a.id === this.selectedId)
      ) {
        this.selectedId = null;
        this.currentArticle = null;
      }
    } catch (error) {
      this.fail(error);
    } finally {
      this.loadingList = false;
    }
  }

  /** Appends the next page. Safe to call spuriously — `loadArticles` guards. */
  loadMore() {
    void this.loadArticles({ reset: false });
  }

  /**
   * Fetches one article's full body into `currentArticle`.
   *
   * Holding down `j` starts a request per row, and they can come back out of
   * order; `articleRequest` stamps each one so a stale response cannot
   * overwrite — or clear the loading flag of — a newer selection. Failures land
   * in the status bar.
   */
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
        this.fail(error);
      }
    } finally {
      if (request === this.articleRequest) this.loadingArticle = false;
    }
  }

  /* ---- selection ---- */

  /**
   * Selects an article, loads its body, and marks it read.
   *
   * The read side effect is the design: opening an article is what reads it,
   * there is no separate confirmation. On narrow layouts this also switches to
   * the reader screen. Both the load and the mark report failures to the status
   * bar rather than throwing.
   */
  async select(id: number) {
    this.selectedId = id;
    this.narrowView = "reader";
    this.persistUiState();
    await this.loadCurrentArticle(id);
    // Opening an article is what marks it read, per the handoff.
    await this.markRead(id, true);
  }

  /**
   * Moves the selection by `delta` rows, clamped to the list.
   *
   * Clamps at both ends rather than wrapping, and with nothing selected starts
   * at the top going down or the bottom going up. Pages in more rows five
   * before the end so scrolling never visibly stalls. Since it goes through
   * `select`, moving marks each article it lands on read.
   */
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

  /**
   * Switches the sidebar scope and reloads the list.
   *
   * A no-op if the filter is unchanged, so re-clicking the active row does not
   * throw away the loaded pages. Persisted to `ui_state`, and returns to the
   * list screen on narrow layouts.
   */
  setFilter(filter: Filter) {
    if (filterEquals(filter, this.activeFilter)) return;
    this.activeFilter = filter;
    this.narrowView = "list";
    this.persistUiState();
    void this.loadArticles({ reset: true });
  }

  /**
   * Toggles the list header's `--unread` flag.
   *
   * Persisted to `ui_state` and reloads the list, since it changes the query
   * rather than filtering what is already loaded.
   */
  toggleUnreadOnly() {
    this.unreadOnly = !this.unreadOnly;
    this.persistUiState();
    void this.loadArticles({ reset: true });
  }

  /* ---- mutations (optimistic, then re-read) ---- */

  /**
   * Applies `patch` to a row in the list and to the reader if it is showing.
   *
   * Both have to be updated: the same article is two objects, and patching only
   * the list leaves the open reader showing a stale star.
   */
  private patchArticle(id: number, patch: Partial<ArticleListItem & ArticleFull>) {
    this.articles = this.articles.map((a) => (a.id === id ? { ...a, ...patch } : a));
    if (this.currentArticle?.id === id) {
      this.currentArticle = { ...this.currentArticle, ...patch };
    }
  }

  /**
   * Sets one article's read state.
   *
   * Applies optimistically and rolls back if the write fails, so the list never
   * pauses on a local database. A no-op when the row already has that state,
   * which keeps `select` from writing on every keystroke through the list.
   * Failures go to the status bar.
   */
  async markRead(id: number, read: boolean) {
    const article = this.articles.find((a) => a.id === id);
    if (article && article.isRead === read) return;

    this.patchArticle(id, { isRead: read });
    try {
      await api.setRead([id], read);
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isRead: !read });
      this.fail(error);
    }
  }

  /**
   * Flips the read state of an article, defaulting to the selection.
   *
   * Does nothing with nothing selected, which is what makes it safe to bind
   * straight to a key. Failures go to the status bar.
   */
  async toggleRead(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articleById(id);
    if (!article) return;
    await this.markRead(id, !article.isRead);
  }

  /**
   * Marks a whole scope read — a feed, a folder, or one of the filters.
   *
   * Defaults to the active scope, which is what `M` uses. The sidebar's context
   * menu passes an explicit filter instead, so right-clicking a feed clears
   * that feed whatever the list happens to be showing.
   *
   * Deliberately *not* the visible list: it ignores the search text and the
   * `--unread` flag, so searching and pressing `M` marks the entire feed rather
   * than the handful of rows on screen. That is a defensible thing to want, but
   * it is not what "mark all read" sounds like next to a filtered list, so the
   * binding is called "mark feed read" and the confirmation names the scope it
   * actually cleared.
   */
  async markScopeRead(filter: Filter = this.activeFilter) {
    // Named from the filter being cleared, not `this.scope`, or clearing one
    // feed from the sidebar would report the name of whatever is on screen.
    const scope = filterLabel(filter, this.feeds, this.folders);
    try {
      const changed = await api.markFilterRead(filter);
      this.notify(
        changed === 0 ? `nothing unread in ${scope}` : `marked ${changed} read in ${scope}`,
      );
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Flips an article's starred flag, defaulting to the selection.
   *
   * Applies the guess immediately, then overwrites it with whatever the backend
   * says the state now is — the backend, not the store, decides. Rolls back to
   * the previous value on failure and reports it in the status bar.
   */
  async toggleStar(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articleById(id);
    if (!article) return;

    this.patchArticle(id, { isStarred: !article.isStarred });
    try {
      const starred = await api.toggleStar(id);
      // Trust the backend's answer over the guess.
      this.patchArticle(id, { isStarred: starred });
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isStarred: article.isStarred });
      this.fail(error);
    }
  }

  /**
   * Flips an article's saved flag, defaulting to the selection.
   *
   * Same shape as `toggleStar`: optimistic, corrected by the backend's returned
   * value, rolled back and reported in the status bar on failure.
   */
  async toggleSaved(id: number | null = this.selectedId) {
    if (id === null) return;
    const article = this.articleById(id);
    if (!article) return;

    this.patchArticle(id, { isSaved: !article.isSaved });
    try {
      const saved = await api.toggleSaved(id);
      this.patchArticle(id, { isSaved: saved });
      await this.reloadCounts();
    } catch (error) {
      this.patchArticle(id, { isSaved: article.isSaved });
      this.fail(error);
    }
  }

  /**
   * Opens the selected article's link in the user's browser.
   *
   * Feeds do sometimes carry entries with no link, so that case says so in the
   * status bar rather than failing silently.
   */
  async openCurrent() {
    const url = this.currentArticle?.url;
    if (!url) {
      this.notify("this article has no link");
      return;
    }
    await this.openUrl(url);
  }

  /**
   * Hands a URL to the system browser.
   *
   * The backend rejects anything that is not http(s), since links in article
   * content are third-party data; that rejection arrives as a status message.
   */
  async openUrl(url: string) {
    try {
      await api.openInBrowser(url);
    } catch (error) {
      this.fail(error);
    }
  }

  /* ---- search ---- */

  /**
   * Updates the search text and reloads once typing settles.
   *
   * Debounced so a typed word is one query rather than one per character. The
   * text itself updates immediately, so the input stays responsive.
   */
  setSearch(query: string) {
    this.searchQuery = query;
    clearTimeout(this.searchTimer);
    this.searchTimer = setTimeout(() => void this.loadArticles({ reset: true }), SEARCH_DEBOUNCE_MS);
  }

  /** Enters the search box, which also puts the app into INSERT mode. */
  focusSearch() {
    this.searchActive = true;
  }

  /** Leaves the search box but keeps the query and its results. */
  blurSearch() {
    this.searchActive = false;
  }

  /**
   * Leaves the search box and drops the query, restoring the unfiltered list.
   *
   * Only reloads if there was actually a query, so escaping out of an empty
   * search box costs nothing.
   */
  clearSearch() {
    this.searchActive = false;
    if (!this.searchQuery) return;
    this.searchQuery = "";
    clearTimeout(this.searchTimer);
    void this.loadArticles({ reset: true });
  }

  /* ---- feeds ---- */

  /**
   * Collapses or expands a folder in the sidebar.
   *
   * Optimistic and persisted, since collapse state is a preference that should
   * survive a restart. Reverts and reports if the write fails.
   */
  async toggleFolder(id: number) {
    const folder = this.folders.find((f) => f.id === id);
    if (!folder) return;
    const collapsed = !folder.collapsed;
    this.folders = this.folders.map((f) => (f.id === id ? { ...f, collapsed } : f));
    try {
      await api.setFolderCollapsed(id, collapsed);
    } catch (error) {
      this.folders = this.folders.map((f) => (f.id === id ? { ...f, collapsed: !collapsed } : f));
      this.fail(error);
    }
  }

  /**
   * Syncs every feed. Ignores backoff — this is the user asking.
   *
   * Returns as soon as the sync has started, not when it finishes: progress
   * arrives on the `sync:*` events, so the UI is never blocked on the network.
   * Only a failure to *start* reaches the status bar; per-feed failures show as
   * a `!` on the feed row.
   */
  async refresh() {
    try {
      await api.refreshAll();
    } catch (error) {
      this.fail(error);
    }
  }

  /* ---- settings ---- */

  /** Reads the stored settings, keeping the defaults if the read fails. */
  private async loadSettings() {
    try {
      this.settings = await api.getSettings();
    } catch (error) {
      // Falling back to the defaults already in `settings` is better than
      // refusing to open.
      this.fail(error);
    }
  }

  /**
   * Saves settings. Throws so the prompt can show why and keep the values.
   *
   * Deliberately unlike the rest of this class, which swallows errors into the
   * status bar: a transient message would vanish while the user is still
   * looking at the prompt, and closing it would lose what they typed.
   *
   * Saving can delete articles (retention), so the result says how many went
   * rather than letting it happen silently.
   */
  async saveSettings(settings: Settings) {
    const saved = await api.setSettings(settings);
    this.settings = saved.settings;

    const parts = ["settings saved"];
    if (saved.pruned > 0) parts.push(`pruned ${saved.pruned} old article${saved.pruned === 1 ? "" : "s"}`);
    this.notify(parts.join(" · "));

    if (saved.pruned > 0) {
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    }
  }

  /**
   * Refreshes a single feed. Ignores backoff — the user asked for this one.
   *
   * Like `refresh`, returns once the sync has started; the result arrives on
   * the `sync:*` events. Failures reach the status bar.
   */
  async refreshFeed(id: number) {
    try {
      await api.refreshFeed(id);
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Subscribes and selects the new feed. Throws so the modal can show why.
   *
   * Deliberately unlike the rest of this class, which swallows errors into the
   * status bar: "duplicate feed" or "no feed found" needs to appear next to the
   * URL box, with the typed URL still there to correct.
   *
   * `url` may be a feed or a site to discover one from. Returns the new feed,
   * which is also what the list switches to.
   */
  async addFeed(url: string, folderId: number | null): Promise<Feed> {
    const feed = await api.addFeed(url, folderId);
    await this.reloadCounts();
    this.setFilter({ kind: "feed", id: feed.id });
    return feed;
  }

  /**
   * Unsubscribes from a feed and deletes its articles.
   *
   * Falls back to the all-articles scope if the list was showing the feed that
   * just went, which would otherwise leave an empty list under a dead filter.
   * Failures reach the status bar.
   */
  async removeFeed(id: number) {
    try {
      await api.removeFeed(id);
      // The list may have been showing the feed we just deleted.
      if (filterEquals(this.activeFilter, { kind: "feed", id })) {
        this.activeFilter = { kind: "all" };
      }
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Gives a feed a local title, overriding the one it publishes.
   *
   * Reloads the list too, since rows carry the feed title. Failures reach the
   * status bar.
   */
  async renameFeed(id: number, title: string) {
    try {
      await api.renameFeed(id, title);
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Moves a feed into a folder, or to the top level with `null`.
   *
   * Only the sidebar is reloaded — which folder a feed sits in does not change
   * which articles match. Failures reach the status bar.
   */
  async moveFeed(id: number, folderId: number | null) {
    try {
      await api.moveFeed(id, folderId);
      await this.reloadCounts();
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Creates a folder and returns its id, reusing one whose name already
   * matches.
   *
   * Throws rather than reporting, like `addFeed`: the only caller is the
   * add-feed modal making a folder to file the new feed into, so it needs the
   * id back and has somewhere to show a blank-name rejection.
   */
  async createFolder(name: string): Promise<number> {
    const id = await api.createFolder(name);
    await this.reloadCounts();
    return id;
  }

  /** Renames a folder. Failures reach the status bar. */
  async renameFolder(id: number, name: string) {
    try {
      await api.renameFolder(id, name);
      await this.reloadCounts();
    } catch (error) {
      this.fail(error);
    }
  }

  /**
   * Deletes the folder. Its feeds survive as uncategorized.
   *
   * Falls back to the all-articles scope if the list was showing the folder
   * that just went. Failures reach the status bar.
   */
  async deleteFolder(id: number) {
    try {
      await api.deleteFolder(id);
      if (filterEquals(this.activeFilter, { kind: "folder", id })) {
        this.activeFilter = { kind: "all" };
      }
      await Promise.all([this.reloadCounts(), this.loadArticles({ reset: true })]);
    } catch (error) {
      this.fail(error);
    }
  }
}
