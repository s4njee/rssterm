# rssterm — Epics & Stories

Execution order follows the epic numbering; stories within an epic are ordered by dependency.
Reference: `plan.md` (architecture, IPC surface, tokens) and the design handoff, now vendored
read-only in `design/`.

## Status

**Tauri v1 is deprecated.** This is its verification record. Active work follows [plan-gpui.md](plan-gpui.md).

**v1 is built and verified.** E1–E11 are complete; every story below is implemented and its
acceptance criteria checked against the running app. See "Verification record" at the bottom
for what was actually exercised, and "Deferred" for the deliberate gaps.

---

## E1 — Project scaffold & foundations

**Goal:** a running Tauri 2 + Svelte 5 app with the design system in place.

- **E1.1 Scaffold Tauri app**
  Create the Tauri 2 + Svelte 5 + TypeScript + Vite project in this repo (`npm create tauri-app`), `git init`, sensible `.gitignore`. Window: default 1420×900, min 700×600, title `rssterm`, dark background `#0a0b0a` (no white flash on launch).
  *Accept:* `npm run tauri dev` opens a dark window; `cargo clippy` and `svelte-check` pass.

- **E1.2 Design tokens & global styles**
  Global stylesheet with the CSS variables from `plan.md` §6, `@fontsource/jetbrains-mono` (400/500/700) bundled, `::selection` styling, custom scrollbar (8px, `#232323` thumb), global reset: no border-radius, no transitions, `box-sizing:border-box`.
  *Accept:* a token sample page renders in JetBrains Mono with exact hexes; app works with network disabled (font is local).

- **E1.3 Static app shell**
  `App` layout with `TopBar` (38px), three fixed panes (250px / 380px / flex), `StatusBar` (30px), hairline borders, hardcoded placeholder content matching the handoff.
  *Accept:* side-by-side with `RSS Reader.dc.html`, structure/spacing/colors match; panes scroll independently.

- **E1.4 Copy design reference into repo**
  Add `design/` with the three handoff files for future reference.
  *Accept:* files committed; README notes they are reference-only.

## E2 — Data layer

**Goal:** SQLite schema + repository behind typed Tauri commands.

- **E2.1 Database bootstrap & migrations**
  `rusqlite` (bundled) connection in Tauri managed state (single connection behind a mutex), DB file in `app_data_dir()/rssterm.db`, WAL mode, numbered migrations via `user_version`, schema from `plan.md` §4.
  *Accept:* app creates DB on first launch; re-launch is idempotent; unit test covers migration from empty.

- **E2.2 Repository functions**
  Rust module with typed fns: folders/feeds/articles CRUD, `list_articles(filter, search, limit, offset)`, `unread_summary()` (SQL aggregates), state toggles. Serde models for IPC (`ArticleListItem` excludes body).
  *Accept:* unit tests with an in-memory DB cover each filter (`all/unread/starred/saved/feed/folder`), search LIKE across title+feed name, and unread aggregation.

- **E2.3 IPC commands + error type**
  Wire repository into `#[tauri::command]`s per `plan.md` §5 with a serializable `AppError`. Frontend `src/lib/api.ts` with typed wrappers.
  *Accept:* frontend can invoke every read command against a seeded DB from the devtools console.

- **E2.4 Dev seed fixture**
  Debug-only command/flag that seeds the handoff's demo data (3 folders, 8 feeds, ~10 articles incl. the "calm interfaces" article body) for UI development and screenshots.
  *Accept:* fresh run with seed flag reproduces the handoff's counts (55 unread, ★ 8, ↓ 3).

## E3 — Feed sync engine

**Goal:** real feeds in, articles stored, refresh on demand and on interval.

- **E3.1 Fetch + parse pipeline**
  `reqwest` GET with conditional headers (ETag/Last-Modified), 15s timeout, redirect cap, `rssterm/<version>` user-agent; parse via `feed-rs`; guid derivation (entry id → link → title+date hash).
  *Accept:* unit tests parse RSS2/Atom/JSON Feed fixtures; 304 short-circuits without touching articles.

- **E3.2 Sanitization**
  `ammonia` pass over content/summary: strip scripts/handlers/iframes/styles, allow basic text markup + `https` images, absolutize relative URLs against the feed's site URL.
  *Accept:* unit test proves `<script>`/`onclick` stripped; relative img/href resolved.

- **E3.3 Upsert & state preservation**
  Upsert by `(feed_id, guid)`: new → unread; existing → refresh content/title only, never touch `is_read/is_starred/is_saved`.
  *Accept:* unit test syncs same fixture twice — no dupes, a starred+read article stays starred+read after content change.

- **E3.4 Refresh orchestration + events**
  `refresh_all`/`refresh_feed` commands; bounded-concurrency (~6) tokio sync over all feeds; per-feed errors stored on the feed, never aborting the batch; emit `sync:started/feed-updated/finished/error`. Interval scheduler (default 15 min) started on app launch.
  *Accept:* with 3+ real feeds, `refresh_all` populates articles; one dead feed URL shows an error but others sync; events observable from frontend.

- **E3.5 Feed autodiscovery**
  `add_feed(url)`: if the response is HTML, discover `<link rel="alternate" type="application/rss+xml|atom+xml">` and use it; fetch + insert feed with initial articles.
  *Accept:* adding `https://news.ycombinator.com` (site URL, not feed URL) resolves and subscribes to its RSS feed.

## E4 — Sidebar

**Goal:** live filters, folders, and feeds with unread counts.

- **E4.1 Filter rows**
  `FILTERS` section: `all`, `★ starred`, `↓ read later` with live counts from `unread_summary` (starred/saved counts are total, not unread). Active filter: `--accent-bg` background, 2px left accent border, count in accent green.
  *Accept:* clicking a filter reloads the article list; active styling matches handoff.

- **E4.2 Folder + feed tree**
  `FEEDS` section: folder rows (`▾/▸` toggle, right-aligned unread total) and nested feed rows at 28px indent — `›` connector (accent if unread > 0, `--text-dim` otherwise), ellipsis-truncated name, unread count (accent if > 0). Collapse state persists via `set_folder_collapsed`.
  *Accept:* counts live-update after mark-read and after sync events; collapse survives restart.

- **E4.3 Feed selection as filter**
  Clicking a feed (or folder) filters the article list to it; selected feed row gets `--accent-bg-neutral` background; list header reflects it (`$ grep <feed> --unread`).
  *Accept:* matches handoff's `smashing mag` selected state.

## E5 — Article list

**Goal:** the middle pane fully wired to the DB.

- **E5.1 List rows & states**
  Rows per handoff: leading `●` (accent, unread) / `○` (`--dot-read`, read); title 13px (`--text-primary` unread, `--text-muted` read); meta line `feed · relative-time` (`--text-faint` / `--text-dim`). Shared relative-time util ("18m", "2h", "1d") with a 30s re-render tick.
  *Accept:* visual match with handoff for unread, read, and selected rows.

- **E5.2 Selection → reader**
  Click or `Enter` selects: row gets `--accent-bg` + 2px left accent border + `--text-strong` title (+ trailing `★` if starred); reader pane loads via `get_article`; selection auto-marks read.
  *Accept:* selecting an unread article decrements counts everywhere (top bar, sidebar, status bar "x of N").

- **E5.3 List header**
  44px header: `$ grep <scope> --unread` (scope = active filter/feed name) + right `[/]` hint. Header reflects the search query when active (`$ grep "query"`).
  *Accept:* header text tracks filter and search state.

- **E5.4 Pagination / windowing**
  Load list in pages (e.g. 200) with scroll-triggered fetch; keyboard selection works across page boundaries.
  *Accept:* 2,000-article seeded feed scrolls smoothly and `j` past the loaded window fetches more.

## E6 — Reader pane

**Goal:** the article view with terminal-flavored typography.

- **E6.1 Article header block**
  Breadcrumb `feed / folder / slug.md` (`--text-faint`), accent kicker `# FOLDER`, h1 (30px/700/-0.02em/`--text-strong`), byline `@author · N min · 2h ago` (read-time estimated from word count).
  *Accept:* matches handoff header block for the seeded article.

- **E6.2 Action chips**
  `★ star` / `✓ mark read` / `↓ save` / `↗ open` — 12px, 1px border chips; active states in accent (starred → `★ star` green; read ↔ `✓ mark unread` etc.). Wired to the same actions as keybinds.
  *Accept:* chip clicks mutate state and counts; chip labels/colors reflect current article state.

- **E6.3 Article body rendering**
  Render sanitized HTML inside a styled container: body 15px/1.8/`--text-body`; h2+ 17px/700/`--text-primary` with literal `## ` prefix (CSS `::before`); blockquote `> `-prefixed, 2px accent left border; links accent-colored; images max-width 100%; code blocks in panel background. Max-width 720px, padding 40px 56px 80px.
  *Accept:* seeded article matches handoff; a real-world feed article (with links/images/code) renders cleanly; external links open in system browser, not the webview.

- **E6.4 Empty state**
  Nothing selected → quiet placeholder (e.g. `no article selected — j/k to navigate, enter to read`) in `--text-dim`.
  *Accept:* fresh launch shows the placeholder instead of a blank pane.

## E7 — Keyboard system & status bar

**Goal:** the primary interaction model.

- **E7.1 Keyboard controller**
  Window-level handler with mode awareness (`NORMAL`/`INSERT` per `plan.md` §6): `j/k` move selection (scrolls into view), `Enter` open in reader, `o` open in browser, `s` star, `m` toggle read, `r` refresh all, `a` add-feed modal, `/` focus search, `?` help, `Esc` close/blur. No browser-default conflicts (e.g. `/` quick-find suppressed).
  *Accept:* every handoff keybind works; typing in search never triggers actions; `Esc` always returns to NORMAL.

- **E7.2 Status bar**
  30px bar: mode chip (`NORMAL` accent / `INSERT`), `x of N` position for the current list, right-aligned keybind legend per handoff.
  *Accept:* mode flips when search/add-feed focused; position updates with `j/k`.

- **E7.3 Help overlay**
  `?` opens a centered panel (panel bg, hairline border) listing all bindings; `Esc`/`?` closes.
  *Accept:* matches app aesthetic; keyboard-dismissable; underlying keys inert while open.

- **E7.4 Top bar live state**
  `● rssterm · N unread` (live), `[r]efresh` / `[a]dd feed` as clickable hints (bracketed letter `--text-secondary`, rest `--text-muted`), `synced Nm ago` from last sync (ticks every 30s; shows `syncing…` + accent dot pulse-free state while a sync runs).
  *Accept:* refresh via click and via `r` both update the timestamp; unread total always equals sidebar `all` count.

## E8 — Feed management

**Goal:** subscribe, organize, and migrate.

- **E8.1 Add-feed modal**
  `a` opens a terminal-style prompt (`$ add <url>`): paste URL → autodiscovery (E3.5) → optional folder pick (existing or new) → subscribe; inline error line on failure (`! could not parse feed`). `Esc` cancels.
  *Accept:* site URL and direct feed URL both work; new articles appear without restart.

- **E8.2 Manage feeds (rename / move / remove)**
  Context menu (right-click) on sidebar feed rows: rename, move to folder, remove (with confirm; cascades articles). Same for folder rename/delete.
  *Accept:* all operations reflected immediately in sidebar and DB.

- **E8.3 OPML import/export**
  `import_opml(path)` (file picker via `tauri-plugin-dialog`) creating folders from `<outline>` nesting, skipping duplicate URLs, returning a summary; `export_opml` writing current subscriptions.
  *Accept:* round-trip test — export then import into a fresh DB yields identical feeds/folders; a Feedly/NetNewsWire-exported OPML imports.

## E9 — Search

**Goal:** `/` filters the list instantly.

- **E9.1 Search input & filtering**
  `/` focuses a search input in the list header; queries `list_articles` with LIKE across article title + feed name, scoped to the active filter; debounced ~150ms; `Esc` clears and restores.
  *Accept:* matches handoff intent ("filter list by query across titles/feeds"); `j/k` + `Enter` work on results; empty result shows `no matches` row.

## E10 — Narrow layout (mobile design)

**Goal:** the handoff's mobile screens as the < 900px window layout.

- **E10.1 Narrow list screen**
  Single column: header block (accent `~/feeds/<scope>` path + `N unread` in 22px), full-width article rows (14px title, `14px 20px` padding), bottom nav `≡ feed · ★ star · ▾ folders · / search` (active item accent).
  *Accept:* resizing below 900px swaps layout with state (filter/selection) preserved.

- **E10.2 Narrow reader screen**
  Selecting an article replaces the list: nav bar `‹ all` back + `★ ✓ ↗` actions, article at 24px h1 / handoff mobile spacing. Back (or `Esc`) returns to the list at the same scroll position.
  *Accept:* matches handoff mobile reader; keyboard map still works.

- **E10.3 Narrow folders & search overlays**
  Bottom-nav `▾ folders` opens the sidebar content as a full-screen overlay; `/ search` focuses a search header. `★ star` switches to the starred filter.
  *Accept:* all four nav items functional; overlay dismisses on selection.

## E11 — Polish & packaging

**Goal:** shippable v1.

- **E11.1 Loading / error / empty states**
  Skeleton-free (terminal feel): brief `loading…` lines in `--text-dim`; per-feed sync errors surface as a `!` glyph on the feed row with the error in a tooltip/status line; zero feeds → onboarding empty state (`no feeds yet — [a]dd your first`).
  *Accept:* new-user first-run flow is coherent; a failing feed is visible but non-blocking.

- **E11.2 Persistence of UI state**
  Persist active filter, selected article, collapse states, window size/position across restarts (small `ui_state` table or store plugin).
  *Accept:* restart restores the previous session's view.

- **E11.3 App identity & builds**
  App icon (terminal-green on dark), bundle identifier, `tauri build` producing a signed-or-unsigned macOS `.app`/`.dmg`; version + repo README (features, keybind table, screenshot).
  *Accept:* `npm run tauri build` artifact launches standalone and syncs feeds.

- **E11.4 Hardening pass**
  Strict CSP (no remote script; `img-src https:`), `open_in_browser` allows only http/https, dependency audit (`cargo audit`), final clippy/svelte-check clean, fixture-based tests green in CI (GitHub Actions: fmt, clippy, cargo test, svelte-check, build).
  *Accept:* CI pipeline green on main.

---

## Suggested build order

E1 → E2 → E3 (real data end-to-end) → E4/E5/E6 (three panes, can be parallelized) → E7 (keyboard) → E8/E9 → E10 → E11.

**Definition of done (v1):** all handoff keybinds functional; visual parity with `RSS Reader.dc.html` desktop + narrow layouts; 3 real-world feeds (RSS2/Atom/site-URL autodiscovery) syncing on interval with correct unread counts; OPML round-trip; packaged build runs offline with cached content.

---

## Verification record

Checked against the running `.app`, not just tests:

| What | Result |
|---|---|
| 3 real feeds | Hacker News (RSS2, 30 articles), Rust Blog (Atom, 10), Lobsters (25) |
| Autodiscovery | Typed bare `lobste.rs` → resolved to `https://lobste.rs/rss` |
| Unread counts | 54 → 84 → 119 as feeds landed; decremented correctly per feed/folder on read |
| Sanitization | 0 rows containing `<script`, `onclick=`, or `javascript:` after syncing real feeds |
| Keyboard | `j/k/enter/o/s/m/a` on the app; `?`, `/`, `esc` verified via real key events |
| Per-feed error isolation | Seed's dead `example.com` feeds show `!`; the 3 real feeds sync fine alongside |
| Narrow layout | Resized under 900px and back; filter + selection preserved both ways |
| Search | `/` then `rust` → `$ grep rust`, 10 hits across `all`, matching title *and* feed name |
| Feed context menu | `move to dev` moved Rust Blog and recomputed the folder count 18 → 26 |
| OPML export | File ▸ Export wrote valid OPML 2.0 with folders nested, loose feeds at top |
| OPML import | Re-imported that file: 11 feeds unchanged, 0 duplicate URLs, no duplicated folders |
| Restart | Restored filter, selection and window size; feeds picked up new articles on launch |
| Pagination | 2,524-article feed: opened at 200 rows, scrolling paged 200 → 400 → 600, `j` reached 401 |
| Automated | 65 Rust tests, `cargo fmt --check`, `cargo clippy` (0), `svelte-check` (0), `cargo audit` (0 vulns) |

### Bugs this verification caught

1. Top bar reported **"synced just now" when every feed had failed** — `lastSyncedAt` came from
   the finish event rather than from feeds that actually succeeded.
2. Pressing `/` or `a` **left a stray character in the input it focused**: `preventDefault()`
   does not stop insertion once focus moves during the same keydown dispatch. Focus is now
   deferred a task.
3. The dev seed **fired a doomed refresh on every launch**, painting error glyphs the design
   does not have; it now marks its feeds synced, and startup only syncs if stale (>5 min).
4. A status message **permanently replaced the status bar's keybind legend**; messages are now
   transient (6s), with lasting failures shown as `!` on the feed row instead.

## Deferred (deliberate)

- **Native mobile** (Tauri iOS/Android). The handoff's phone screens ship as the <900px
  responsive layout (E10), per plan.md §1. Mobile icon sets were removed from `src-tauri/icons`.
- **Full-text extraction** for feeds that ship summaries only — the reader shows what the feed
  provides and offers `o` to open the original (plan.md §9).
- **Code signing / notarization.** CI proves the bundle assembles; it is unsigned.
- **`gg` chord.** A bare `g` jumps to the top instead, avoiding a chord state machine.
- **Title-edit dedup caveat.** For feeds shipping no `<guid>`, feed-rs's generated id folds in
  the title, so an edited title creates a second article. Documented in `sync/parse.rs`.
