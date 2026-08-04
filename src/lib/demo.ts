/**
 * An in-memory backend so the UI runs in a plain browser.
 *
 * Everything reaches Rust through `window.__TAURI_INTERNALS__.invoke` — even
 * `listen`, which is `invoke('plugin:event|listen')` underneath — so standing in
 * for that one function is enough to run the whole frontend with no Tauri, no
 * SQLite and no network. `api.ts` and the store are untouched and unaware.
 *
 * Used for screenshots and for working on the UI without a Rust rebuild in the
 * loop. Loaded only when Tauri is absent (see `main.ts`), so it never ships
 * inside the app.
 *
 * The data is the set from the original design handoff, which is what the
 * layout was drawn against.
 */
import type { ArticleFull, ArticleListItem, Feed, Filter, Folder, HnComment, HnCommentsResponse, Settings } from "./types";

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const now = () => Math.floor(Date.now() / 1000);

interface DemoArticle extends ArticleListItem {
  author: string | null;
  url: string;
  contentHtml: string;
  folderName: string | null;
}

const folders: Folder[] = [
  { id: 1, name: "dev", collapsed: false, sortOrder: 0, unreadCount: 0 },
  { id: 2, name: "design", collapsed: false, sortOrder: 1, unreadCount: 0 },
  { id: 3, name: "industry", collapsed: false, sortOrder: 2, unreadCount: 0 },
];

const feeds: Feed[] = [
  ["hacker news", 1],
  ["github blog", 1],
  ["lobsters", 1],
  ["css-tricks", 2],
  ["smashing mag", 2],
  ["the verge", 3],
  ["ars technica", 3],
  ["stratechery", 3],
].map(([title, folderId], index) => ({
  id: index + 1,
  folderId: folderId as number,
  title: title as string,
  feedUrl: `https://${String(title).replace(/\s+/g, "-")}.example/feed.xml`,
  siteUrl: `https://${String(title).replace(/\s+/g, "-")}.example`,
  lastSyncedAt: now() - 4 * MINUTE,
  lastError: null,
  sortOrder: index,
  unreadCount: 0,
}));

const CALM_BODY = `
<p>Every interface makes a demand on the person using it. Some ask for a glance; others ask for everything you have. The difference between the two is rarely the number of features — it is the number of decisions the design quietly makes on your behalf.</p>
<p>A calm interface is not an empty one. It is an interface that knows what you came for and puts that first, then lets the rest recede until you reach for it. Reading is the clearest test of this.</p>
<h2>Attention is a budget, not a well</h2>
<p>Treat every notification, badge, and animated flourish as a withdrawal. Spend where it matters and stay quiet everywhere else. The unread dot earns its place precisely because the rest of the screen refuses to compete with it.</p>
<blockquote><p>"The best reader is the one you forget you are using."</p></blockquote>
<p>This is why restraint reads as quality. When the palette holds to two neutral tones and a single accent, the eye stops hunting for meaning in color and returns to the words.</p>
`;

const GENERIC_BODY = (title: string) => `
<p>${title}. This is demo content: the browser build ships a fixed set of articles so the interface can be explored without subscribing to anything.</p>
<p>In the real app this is the publisher's own markup, sanitized in Rust before it is stored — scripts, event handlers and embedded frames are removed, and relative links are resolved against the feed's site.</p>
<h2>What the reader styles</h2>
<p>Headings wear their markdown prefix, block quotes are marked with the accent, and code is set in the same monospace face as the rest of the app.</p>
<blockquote><p>"Restraint reads as quality."</p></blockquote>
<p>Everything else recedes.</p>
`;

const HN_BODY = `
<div class="hn-story-link"><a href="https://example.com/show-hn-sync-engine">read full article</a></div>
<div class="hn-comments-link"><p><a href="https://news.ycombinator.com/item?id=12345">Comments</a></p></div>
`;

/** feedId, title, age in seconds, read, starred, saved, author */
const SEED: Array<[number, string, number, boolean, boolean, boolean, string]> = [
  [1, "Show HN: a local-first sync engine written in Rust", 18 * MINUTE, false, false, false, "swyx"],
  [1, "The hidden cost of microservices at scale", 41 * MINUTE, false, false, false, "dfranke"],
  [5, "Designing calm interfaces — and why attention is the real currency", 2 * HOUR, false, true, false, "maya_ellison"],
  [4, "Container queries are finally everywhere", 3 * HOUR, false, false, true, "chriscoyier"],
  [6, "Apple's new chip pushes on-device AI further", 4 * HOUR, false, false, false, "nilaypatel"],
  [2, "Introducing repository rulesets for everyone", 5 * HOUR, true, false, false, "github"],
  [7, "Inside the race to standardize passkeys", 6 * HOUR, true, false, true, "dgoodin"],
  [3, "SQLite as an application file format, revisited", 8 * HOUR, true, true, false, "pushcx"],
  [8, "The platform shift nobody is pricing in", DAY, true, false, false, "benthompson"],
  [1, "Why your database is slower than you think", 2 * DAY, false, false, false, "jepsen"],
  [3, "A tiny window manager in 600 lines of C", 2 * DAY + 3 * HOUR, false, false, false, "pushcx"],
  [6, "The quiet death of the settings screen", 3 * DAY, false, true, false, "nilaypatel"],
  [4, "Subgrid, one year on", 3 * DAY + 5 * HOUR, true, false, false, "rachelandrew"],
  [7, "What actually happens when you type a URL", 4 * DAY, false, false, false, "dgoodin"],
  [2, "Shipping smaller binaries with link-time optimization", 5 * DAY, false, false, false, "github"],
  [3, "Why Rust's borrow checker finally clicked for me", 5 * DAY + 4 * HOUR, false, false, false, "pushcx"],
  [1, "Rust in the kernel, two years on", 6 * DAY, true, false, false, "ojwb"],
];

const articles: DemoArticle[] = SEED.map(
  ([feedId, title, age, isRead, isStarred, isSaved, author], index) => {
    const feed = feeds.find((f) => f.id === feedId)!;
    return {
      id: 100 + index,
      feedId,
      feedTitle: feed.title,
      folderName: folders.find((f) => f.id === feed.folderId)?.name ?? null,
      title,
      publishedAt: now() - age,
      isRead,
      isStarred,
      isSaved,
      author,
      url: `${feed.siteUrl}/${index}`,
      contentHtml: title.startsWith("Designing calm") ? CALM_BODY : title.startsWith("Show HN") ? HN_BODY : GENERIC_BODY(title),
    };
  },
);

let settings: Settings = { syncIntervalMinutes: 15, retentionDays: 90 };
const uiState = new Map<string, string>();

/** Mirrors `list_where` in the Rust repository. */
function matches(article: DemoArticle, filter: Filter, search: string | null, unreadOnly: boolean, keepId: number | null) {
  const inScope =
    filter.kind === "all" ||
    (filter.kind === "starred" && article.isStarred) ||
    (filter.kind === "saved" && article.isSaved) ||
    (filter.kind === "feed" && article.feedId === filter.id) ||
    (filter.kind === "folder" &&
      feeds.find((f) => f.id === article.feedId)?.folderId === filter.id);
  if (!inScope) return false;

  if (unreadOnly && article.isRead && article.id !== keepId) return false;

  const query = search?.trim().toLowerCase();
  if (query) {
    const haystack = `${article.title} ${article.feedTitle}`.toLowerCase();
    if (!haystack.includes(query)) return false;
  }
  return true;
}

function withCounts() {
  const unreadFor = (predicate: (a: DemoArticle) => boolean) =>
    articles.filter((a) => !a.isRead && predicate(a)).length;
  return {
    folders: folders.map((folder) => ({
      ...folder,
      unreadCount: unreadFor(
        (a) => feeds.find((f) => f.id === a.feedId)?.folderId === folder.id,
      ),
    })),
    feeds: feeds.map((feed) => ({
      ...feed,
      unreadCount: unreadFor((a) => a.feedId === feed.id),
    })),
  };
}

function listItem(article: DemoArticle): ArticleListItem {
  const { id, feedId, feedTitle, title, publishedAt, isRead, isStarred, isSaved } = article;
  return { id, feedId, feedTitle, title, publishedAt, isRead, isStarred, isSaved };
}

function sorted(list: DemoArticle[]) {
  return [...list].sort((a, b) => (b.publishedAt ?? 0) - (a.publishedAt ?? 0) || b.id - a.id);
}

type Args = Record<string, unknown>;

const commands: Record<string, (args: Args) => unknown> = {
  list_folders: () => withCounts().folders,
  list_feeds: () => withCounts().feeds,

  unread_summary: () => ({
    total: articles.filter((a) => !a.isRead).length,
    starred: articles.filter((a) => a.isStarred).length,
    saved: articles.filter((a) => a.isSaved).length,
  }),

  list_articles: (a) => {
    const hits = sorted(
      articles.filter((article) =>
        matches(article, a.filter as Filter, a.search as string | null, a.unreadOnly as boolean, a.keepId as number | null),
      ),
    );
    const offset = a.offset as number;
    return hits.slice(offset, offset + (a.limit as number)).map(listItem);
  },

  count_articles: (a) =>
    articles.filter((article) =>
      matches(article, a.filter as Filter, a.search as string | null, a.unreadOnly as boolean, a.keepId as number | null),
    ).length,

  get_article: (a): ArticleFull => {
    const article = articles.find((item) => item.id === a.id)!;
    return {
      id: article.id,
      feedId: article.feedId,
      feedTitle: article.feedTitle,
      folderName: article.folderName,
      title: article.title,
      url: article.url,
      author: article.author,
      publishedAt: article.publishedAt,
      contentHtml: article.contentHtml,
      summary: null,
      isRead: article.isRead,
      isStarred: article.isStarred,
      isSaved: article.isSaved,
    };
  },

  set_read: (a) => {
    for (const id of a.ids as number[]) {
      const article = articles.find((item) => item.id === id);
      if (article) article.isRead = a.read as boolean;
    }
  },

  mark_filter_read: (a) => {
    const target = articles.filter(
      (article) => !article.isRead && matches(article, a.filter as Filter, null, false, null),
    );
    target.forEach((article) => (article.isRead = true));
    return target.length;
  },

  toggle_star: (a) => {
    const article = articles.find((item) => item.id === a.id)!;
    article.isStarred = !article.isStarred;
    return article.isStarred;
  },

  toggle_saved: (a) => {
    const article = articles.find((item) => item.id === a.id)!;
    article.isSaved = !article.isSaved;
    return article.isSaved;
  },

  set_folder_collapsed: (a) => {
    const folder = folders.find((item) => item.id === a.id);
    if (folder) folder.collapsed = a.collapsed as boolean;
  },

  rename_folder: (a) => {
    const folder = folders.find((item) => item.id === a.id);
    if (folder) folder.name = a.name as string;
  },

  rename_feed: (a) => {
    const feed = feeds.find((item) => item.id === a.id);
    if (feed) feed.title = a.title as string;
  },

  move_feed: (a) => {
    const feed = feeds.find((item) => item.id === a.id);
    if (feed) feed.folderId = a.folderId as number | null;
  },

  get_settings: () => settings,
  set_settings: (a) => {
    settings = a.settings as Settings;
    return { settings, pruned: 0 };
  },

  get_ui_state: (a) => uiState.get(a.key as string) ?? null,
  set_ui_state: (a) => {
    uiState.set(a.key as string, a.value as string);
  },

  // The demo has no network and nothing to remove, so these are quiet no-ops
  // rather than failures the UI would have to explain.
  refresh_all: () => {},
  refresh_feed: () => {},
  open_in_browser: (a) => {
    window.open(a.url as string, "_blank", "noopener");
  },
  export_opml: () => "<opml version=\"2.0\"><body/></opml>",

  fetch_hn_comments: (a): HnCommentsResponse | null => {
    const article = articles.find((item) => item.id === a.articleId);
    if (!article || !article.contentHtml.includes("ycombinator.com/item?id=")) return null;
    const comments: HnComment[] = [
      {
        author: "pushcx",
        textHtml: "<p>This is a great approach. The local-first model is where things are heading.</p>",
        timeAgo: "2h ago",
        replyCount: 2,
        children: [
          {
            author: "tptacek",
            textHtml: "<p>Agreed. The sync semantics are what make or break these systems though.</p>",
            timeAgo: "1h ago",
            replyCount: 0,
            children: [],
          },
          {
            author: "cperciva",
            textHtml: "<p>How does it handle conflicts when two devices edit the same article?</p>",
            timeAgo: "45m ago",
            replyCount: 1,
            children: [
              {
                author: "swyx",
                textHtml: "<p>Last-write-wins for metadata, CRDT for content. We document the tradeoffs in the README.</p>",
                timeAgo: "30m ago",
                replyCount: 0,
                children: [],
              },
            ],
          },
        ],
      },
      {
        author: "dang",
        textHtml: "<p>Interesting project. Have you considered how this interacts with RSS readers that already have offline support?</p>",
        timeAgo: "1h ago",
        replyCount: 0,
        children: [],
      },
      {
        author: "nilaypatel",
        textHtml: "<p>The Rust implementation is clean. I especially like the semaphore-based concurrency control for HN comments.</p>",
        timeAgo: "30m ago",
        replyCount: 0,
        children: [],
      },
    ];
    return { total: 8, comments, hnUrl: "https://news.ycombinator.com/item?id=12345" };
  },
};

/**
 * Installs the fake backend. Call before mounting the app.
 *
 * Unknown commands resolve to `undefined` rather than throwing: the demo covers
 * what the UI reads and toggles, and a stray call should not put an error in
 * the status bar during a screenshot.
 */
/**
 * Puts the UI into a named state, so `?scene=help` renders the help overlay.
 *
 * Exists so the README screenshots can be regenerated by a script instead of
 * being captured by hand and quietly going stale. Everything here drives the
 * app the way a user would — a click, or a keystroke the global key map picks
 * up — rather than reaching into the store, so a scene that stops working means
 * the interaction stopped working.
 */
function applyScene(scene: string) {
  const press = (key: string) =>
    window.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));

  switch (scene) {
    case "reader":
      document.querySelector<HTMLElement>('[data-article-id="102"]')?.click();
      break;

    case "search": {
      press("/");
      // The search box focuses on a deferred task, so wait for it to exist.
      setTimeout(() => {
        const input = document.querySelector<HTMLInputElement>('input[placeholder$="--search"]');
        if (!input) return;
        input.value = "rust";
        input.dispatchEvent(new Event("input", { bubbles: true }));
      }, 100);
      break;
    }

    case "unread":
      press("u");
      break;

    case "help":
      press("?");
      break;

    case "settings":
      press(",");
      break;

    case "hn":
      document.querySelector<HTMLElement>('[data-article-id="100"]')?.click();
      break;
  }
}

export function installDemoBackend() {
  let nextCallback = 1;

  const scene = new URLSearchParams(window.location.search).get("scene");
  if (scene) {
    // After mount and the first data load, both of which are awaited promises
    // rather than anything observable from out here.
    setTimeout(() => applyScene(scene), 600);
  }

  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args: Args = {}) => {
      // `listen` is invoke underneath. Nothing here emits events, so handing
      // back an id is enough for the store's subscriptions to resolve.
      if (cmd.startsWith("plugin:event|")) return nextCallback++;
      return commands[cmd]?.(args);
    },
    transformCallback: (callback: unknown) => {
      const id = nextCallback++;
      (window as unknown as Record<string, unknown>)[`_${id}`] = callback;
      return id;
    },
    unregisterCallback: () => {},
    convertFileSrc: (path: string) => path,
  };
}
