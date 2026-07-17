/**
 * The demo data from the design handoff, used to build and eyeball the UI
 * before the Rust backend serves real feeds (tasks.md E1.3). The Rust dev seed
 * (E2.4) reproduces this same data; once the UI reads from the API this module
 * is only a test/reference fixture.
 */
import type { ArticleFull, ArticleListItem, Feed, Folder, UnreadSummary } from "./types";

const NOW = Math.floor(Date.now() / 1000);
const ago = (seconds: number) => NOW - seconds;

export const folders: Folder[] = [
  { id: 1, name: "dev", collapsed: false, sortOrder: 0, unreadCount: 20 },
  { id: 2, name: "design", collapsed: false, sortOrder: 1, unreadCount: 4 },
  { id: 3, name: "industry", collapsed: false, sortOrder: 2, unreadCount: 33 },
];

export const feeds: Feed[] = [
  { id: 1, folderId: 1, title: "hacker news", unreadCount: 12 },
  { id: 2, folderId: 1, title: "github blog", unreadCount: 3 },
  { id: 3, folderId: 1, title: "lobsters", unreadCount: 5 },
  { id: 4, folderId: 2, title: "css-tricks", unreadCount: 2 },
  { id: 5, folderId: 2, title: "smashing mag", unreadCount: 2 },
  { id: 6, folderId: 3, title: "the verge", unreadCount: 24 },
  { id: 7, folderId: 3, title: "ars technica", unreadCount: 8 },
  { id: 8, folderId: 3, title: "stratechery", unreadCount: 1 },
].map((f, i) => ({
  ...f,
  feedUrl: `https://example.com/${f.title.replace(/\s+/g, "-")}/feed.xml`,
  siteUrl: `https://example.com/${f.title.replace(/\s+/g, "-")}`,
  lastSyncedAt: ago(4 * 60),
  lastError: null,
  sortOrder: i,
}));

const rows: Array<[number, number, string, number, boolean, boolean]> = [
  // feedId, id, title, publishedAt, isRead, isStarred
  [1, 101, "Show HN: a local-first sync engine written in Rust", ago(18 * 60), false, false],
  [1, 102, "The hidden cost of microservices at scale", ago(41 * 60), false, false],
  [5, 103, "Designing calm interfaces — and why attention is the real currency", ago(2 * 3600), false, true],
  [4, 104, "Container queries are finally everywhere", ago(3 * 3600), false, false],
  [6, 105, "Apple's new chip pushes on-device AI further", ago(4 * 3600), false, false],
  [2, 106, "Introducing repository rulesets for everyone", ago(5 * 3600), true, false],
  [7, 107, "Inside the race to standardize passkeys", ago(6 * 3600), true, false],
  [3, 108, "SQLite as an application file format, revisited", ago(8 * 3600), true, false],
  [8, 109, "The platform shift nobody is pricing in", ago(24 * 3600), true, false],
];

export const articles: ArticleListItem[] = rows.map(
  ([feedId, id, title, publishedAt, isRead, isStarred]) => ({
    id,
    feedId,
    feedTitle: feeds.find((f) => f.id === feedId)!.title,
    title,
    publishedAt,
    isRead,
    isStarred,
    isSaved: false,
  }),
);

/** The article shown in the reader pane in the handoff. */
export const calmInterfaces: ArticleFull = {
  id: 103,
  feedId: 5,
  feedTitle: "smashing mag",
  folderName: "design",
  title: "Designing calm interfaces — and why attention is the real currency",
  url: "https://example.com/smashing-mag/calm-interfaces",
  author: "maya_ellison",
  publishedAt: ago(2 * 3600),
  isRead: false,
  isStarred: true,
  isSaved: false,
  summary: null,
  contentHtml: `
    <p>Every interface makes a demand on the person using it. Some ask for a glance; others ask for everything you have. The difference between the two is rarely the number of features — it is the number of decisions the design quietly makes on your behalf.</p>
    <p>A calm interface is not an empty one. It is an interface that knows what you came for and puts that first, then lets the rest recede until you reach for it. Reading is the clearest test of this.</p>
    <h2>Attention is a budget, not a well</h2>
    <p>Treat every notification, badge, and animated flourish as a withdrawal. Spend where it matters and stay quiet everywhere else. The unread dot earns its place precisely because the rest of the screen refuses to compete with it.</p>
    <blockquote>"The best reader is the one you forget you are using."</blockquote>
    <p>This is why restraint reads as quality. When the palette holds to two neutral tones and a single accent, the eye stops hunting for meaning in color and returns to the words.</p>
  `,
};

export const unreadSummary: UnreadSummary = {
  total: 55,
  starred: 8,
  saved: 3,
  perFeed: Object.fromEntries(feeds.map((f) => [f.id, f.unreadCount])),
  perFolder: Object.fromEntries(folders.map((f) => [f.id, f.unreadCount])),
};
