# rssterm — Implementation Plan

This is the archived Tauri v1 plan. Tauri is deprecated. Active development, verification, and
releases follow [the GPUI plan](plan-gpui.md).

A keyboard-first RSS reader with a terminal aesthetic, built with **Rust + Tauri 2**.
Design reference: `~/Downloads/design_handoff_rss_reader/` (`RSS Reader.dc.html` + `README.md`) — hi-fi, final tokens/spacing/copy are specified there and mirrored below.

## 1. Goals

- Faithful recreation of the handoff design: neutral dark theme, JetBrains Mono everywhere, single green accent (`#00e08a`), sharp panels, no animation.
- Keyboard-first (vim-style): `j/k` navigate, `o` open, `s` star, `m` mark read, `r` refresh, `a` add feed, `/` search, `?` help.
- Local-first: all feeds/articles in SQLite on disk; works offline with previously synced content.
- Desktop three-pane app (sidebar / article list / reader). The handoff's mobile screens are implemented as the **narrow-window responsive layout** (single column, list → reader push); native iOS/Android via Tauri Mobile is explicitly out of scope for v1.

## 2. Tech stack

| Layer | Choice | Rationale |
|---|---|---|
| Shell | Tauri 2.x | Requested; small binaries, Rust backend, good IPC |
| Backend | Rust (stable) | Feed fetching, parsing, persistence, sync scheduling |
| HTTP | `reqwest` (rustls) | Conditional GET (ETag/Last-Modified), redirects, timeouts |
| Feed parsing | `feed-rs` | Handles RSS 0.9x/1.0/2.0, Atom, JSON Feed uniformly |
| HTML sanitization | `ammonia` | Sanitize feed content before rendering in the webview |
| Storage | SQLite via `rusqlite` (bundled) | Local-first, simple, synchronous — wrapped in a dedicated connection behind a mutex/actor; async Tauri commands call into it |
| Frontend | Svelte 5 + TypeScript + Vite | Minimal runtime and fine-grained reactivity suit the instant, no-animation terminal feel; Tauri's first-class template |
| Font | `@fontsource/jetbrains-mono` (400/500/700) | Bundled locally — no Google Fonts request at runtime, works offline |
| OPML | `quick-xml` | Import/export subscriptions |

## 3. Architecture

```
┌────────────────────────── Tauri app ──────────────────────────┐
│  Frontend (Svelte, webview)                                   │
│    stores: articles, feeds, folders, ui (filter/selection/    │
│            search/mode), sync status                          │
│    keyboard controller (global keydown → actions)             │
│        │ invoke (commands)              ▲ emit (events)       │
│  ──────┼────────────────────────────────┼──────────────────   │
│  Backend (Rust)                                               │
│    commands.rs   — IPC surface (thin, typed)                  │
│    sync/         — fetch + parse + upsert pipeline,           │
│                    interval scheduler (tokio task)            │
│    db/           — schema, migrations, repository fns         │
│    models.rs     — serde types shared over IPC                │
└───────────────────────────────────────────────────────────────┘
```

- **Source of truth is SQLite.** The frontend holds a mirror of query results in stores and re-queries after mutations; unread counts are SQL aggregates, never counted client-side.
- **Optimistic UI** for read/star/save toggles: update store immediately, invoke command, roll back on error.
- **Sync engine** runs in Rust: on-demand (`r`, or per-feed) and on an interval (default 15 min). Emits events so the UI updates live: `sync:started`, `sync:feed-updated { feed_id, new_count }`, `sync:finished { synced_at }`, `sync:error { feed_id, message }`.

## 4. Data model (SQLite)

```sql
CREATE TABLE folders (
  id         INTEGER PRIMARY KEY,
  name       TEXT NOT NULL UNIQUE,
  collapsed  INTEGER NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE feeds (
  id            INTEGER PRIMARY KEY,
  folder_id     INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  title         TEXT NOT NULL,          -- display name, lowercase in UI
  feed_url      TEXT NOT NULL UNIQUE,
  site_url      TEXT,
  etag          TEXT,                   -- conditional GET
  last_modified TEXT,
  last_synced_at INTEGER,               -- unix seconds
  last_error    TEXT,
  sort_order    INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE articles (
  id           INTEGER PRIMARY KEY,
  feed_id      INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  guid         TEXT NOT NULL,           -- entry id or link fallback
  title        TEXT NOT NULL,
  url          TEXT,
  author       TEXT,
  published_at INTEGER,                 -- unix seconds
  content_html TEXT,                    -- sanitized
  summary      TEXT,
  is_read      INTEGER NOT NULL DEFAULT 0,
  is_starred   INTEGER NOT NULL DEFAULT 0,
  is_saved     INTEGER NOT NULL DEFAULT 0,  -- "read later"
  created_at   INTEGER NOT NULL,
  UNIQUE (feed_id, guid)
);
CREATE INDEX idx_articles_feed_unread ON articles (feed_id, is_read);
CREATE INDEX idx_articles_published   ON articles (published_at DESC);
```

Migrations: numbered SQL files applied at startup via `user_version` pragma.

## 5. IPC surface

Commands (all return `Result<T, AppError>` serialized as typed errors):

- `list_folders() -> Vec<FolderWithCounts>` — folders + per-folder unread totals
- `list_feeds() -> Vec<FeedWithCounts>` — feeds + per-feed unread counts
- `list_articles(filter, search, limit, offset) -> Vec<ArticleListItem>` — filter = `all | unread | starred | saved | feed(id) | folder(id)`; list items exclude `content_html`
- `get_article(id) -> ArticleFull` — full sanitized body for the reader
- `set_read(ids, read)` / `toggle_star(id)` / `toggle_saved(id)`
- `add_feed(url, folder_id?) -> FeedWithCounts` — fetches, autodiscovers (`<link rel="alternate">`) if given an HTML page, parses, inserts feed + initial articles
- `remove_feed(id)`, `rename_feed(id, title)`, `move_feed(id, folder_id)`
- `create_folder(name)`, `set_folder_collapsed(id, collapsed)`
- `refresh_all()` / `refresh_feed(id)` — triggers sync; progress arrives via events
- `unread_summary() -> { total, per_feed, per_folder }` — cheap aggregate for top bar + sidebar
- `import_opml(path) -> ImportReport`, `export_opml() -> String`
- `open_in_browser(url)` — via `tauri-plugin-opener` (guard: http/https only)

Events (backend → frontend): `sync:started`, `sync:feed-updated`, `sync:finished`, `sync:error`.

## 6. Frontend

### Layout (desktop ≥ 900px)

```
TopBar        38px   ● rssterm · N unread · [r]efresh [a]dd feed · synced Nm ago
├ Sidebar    250px   FILTERS (all / ★ starred / ↓ read later) + FEEDS (folders ▾)
├ ArticleList 380px  header: $ grep <filter> --unread [/]   + rows
└ Reader      flex   breadcrumb / kicker / h1 / byline / action chips / body
StatusBar     30px   NORMAL · x of N · j/k move  o open  s star  m mark read  ? help
```

Components: `App`, `TopBar`, `Sidebar` (`FilterRow`, `FolderRow`, `FeedRow`), `ArticleList` (`ListHeader`, `ArticleRow`), `Reader` (`ActionChips`, `ArticleBody`), `StatusBar`, `HelpOverlay`, `AddFeedModal`, `SearchInput`.

### State (stores)

- `ui`: `activeFilter`, `selectedArticleId`, `searchQuery`, `mode` (`NORMAL` | `INSERT` — INSERT while search/add-feed input is focused), `helpOpen`
- `data`: `folders`, `feeds`, `articles` (current list page), `currentArticle`, `unreadSummary`
- `sync`: `syncing`, `lastSyncedAt` (rendered as "synced Nm ago", re-rendered on a 30s tick)

### Keyboard controller

Single window-level `keydown` handler; ignores events when `mode === INSERT` (except `Esc` → back to NORMAL). Map: `j/k` move selection (auto-scroll into view), `Enter`/click select, `o` open in browser, `s` star, `m` toggle read, `r` refresh all, `a` add-feed modal, `/` focus search, `?` help overlay, `Esc` close overlay/clear search. Selecting an article marks it read (design: selected article loads in reader).

### Design tokens (global CSS variables — exact values from handoff)

```css
--bg-app:#0a0b0a; --bg-panel:#0d0d0d; --accent:#00e08a; --accent-bg:#12211a;
--accent-bg-neutral:#1a1a1a; --border:#232323; --text-strong:#f0f0f0;
--text-primary:#dcdcdc; --text-body:#a8a8a8; --text-secondary:#9a9a9a;
--text-muted:#6a6a6a; --text-faint:#565656; --text-dim:#3c3c3c; --dot-read:#333333;
```

Everything `'JetBrains Mono', monospace`; `::selection { background:var(--accent); color:var(--bg-app) }`; **no border-radius, no transitions/animations**; 1px `var(--border)` hairlines; active rows get 2px left accent border + `--accent-bg`. Icons are Unicode glyphs (`● ○ ★ ↓ ↗ ✓ › ▾ $ #`) — no icon library. Reader typography per handoff: h1 30px/700/-0.02em, body 15px/1.8, h2 17px rendered with literal `## ` prefix, blockquotes `> `-prefixed with 2px accent left border.

### Narrow layout (< 900px window)

Single column matching the mobile handoff: header (`~/feeds/all` + `N unread`) → article list → bottom nav (`≡ feed · ★ star · ▾ folders · / search`); selecting an article swaps to the reader screen with `‹ all` back control. Same components, CSS-driven; folders/search render as overlays.

## 7. Sync pipeline (per feed)

1. GET `feed_url` with `If-None-Match`/`If-Modified-Since` when stored → on 304, touch `last_synced_at` and stop.
2. Parse with `feed-rs`; derive guid (entry id → link → hash of title+date).
3. Sanitize `content`/`summary` with `ammonia` (strip scripts/handlers/iframes; keep sane text markup + images with https src).
4. Upsert by `(feed_id, guid)` — new rows are unread; existing rows update content but **never** reset read/star/save state.
5. Update feed metadata (etag/last_modified/last_synced_at/last_error), emit `sync:feed-updated`.

Feeds sync concurrently (bounded, ~6 at a time) via tokio; per-feed failures are recorded on the feed and never abort the batch.

## 8. Milestones

| # | Milestone | Outcome |
|---|---|---|
| M1 | Scaffold | Tauri 2 + Svelte 5 app boots; tokens + font in place; static shell renders |
| M2 | Data layer | Schema/migrations/repository + seed fixture; commands wired |
| M3 | Sync engine | Add real feed by URL, fetch/parse/store, interval + manual refresh |
| M4 | Three-pane UI | Sidebar/list/reader fully rendered from DB, selection works |
| M5 | Interactions | read/star/save with live counts, keyboard map, search, help overlay |
| M6 | Feed management | add/remove/rename/move feeds, folders, OPML import/export |
| M7 | Polish | narrow layout, empty/error/loading states, packaging, icons |

Detailed epics/stories: see `tasks.md`.

## 9. Risks & open questions

- **Feed content quality varies** — some feeds ship summaries only. v1 renders what the feed provides (`↗ open` for the rest); full-text readability extraction is a possible v2.
- **Webview font rendering** of JetBrains Mono glyphs (`●`, `›`, `▾`) falls back to system fonts for symbols — verify glyph coverage early (M1) and pin fallback fonts if needed.
- **CSP**: article HTML is sanitized in Rust, rendered inside a container with a strict app CSP (allow `img-src https:`, block scripts).
- Time display ("18m", "2h", "1d") and "synced 4m ago" need a shared relative-time util with periodic re-render.

## 10. Verification

- `cargo test` — unit tests for guid derivation, sanitization, upsert idempotency (fixture XML for RSS2/Atom/JSON Feed), OPML round-trip.
- `cargo clippy` + `svelte-check` clean.
- Manual/E2E script per milestone: `npm run tauri dev`, add 3 real feeds (e.g. HN, a WordPress RSS2 feed, an Atom feed), verify unread counts match DB (`sqlite3` spot-check), exercise every keybind, resize below 900px for narrow layout, kill network and confirm cached reading works.
- Visual pass against `RSS Reader.dc.html` open side-by-side (exact hex/spacing per token table).
