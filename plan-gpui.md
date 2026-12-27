# rssterm — move from Tauri + Svelte to GPUI (xxplorer's Dark theme)

Status: active. GPUI is rssterm's maintained app. Tauri is deprecated. Mockup:
[`design/rssterm-dark.html`](design/rssterm-dark.html).

`plan.md` stays as the record of the Tauri build. This file is the plan for replacing the Svelte
webview with a native GPUI front end that looks and behaves like a sibling of **xxplorer**
(`freya.local:~/Projects/xcalibur/xxplorer`) in its **Dark** theme (`blackbird::Scheme::MkitDark`),
built on the same `blackbird` GUI kit and **mkit** components.

---

## 0. Summary

- **What changes:** the whole front end (`src/`, 25 Svelte/TS files, ~4.5k lines) is rewritten as
  GPUI views. The Tauri shell (`lib.rs`, `commands.rs`, `menu.rs`, plugins) goes away.
- **What stays:** the Rust backend (`db/`, `sync/`, `opml.rs`, `settings.rs`, `models.rs`,
  `error.rs`) moves almost unchanged into a headless crate. SQLite schema, sync engine, retention,
  OPML, HN comments and their 860 lines of repo tests all carry over. Tauri is only touched in five
  places today (`lib.rs`, `commands.rs`, `menu.rs`, one `From<tauri::Error>`, the sync emitter).
- **What it looks like:** xxplorer's Dark theme with its Red background tint — a flush, all but
  black sidebar (`#050303`) with the window buttons on top, and one rounded `#0c0909` content panel
  holding the toolbar (breadcrumb +
  search), a single-line virtualized article table, the reader and xxplorer's status bar. Inter for
  UI and prose, OpenMono for data. The accent is xxplorer's **Red** preset (`#e5484d`): it marks
  unread, focus and primary actions, and tints the selected row. rssterm keeps its identity
  through the red, the NORMAL/INSERT mode chip, key hints and vim keys.
- **Recommended home:** inside the xcalibur monorepo as `xcalibur/rssterm/`, next to xxplorer,
  xxtract and xxbackup, so it shares `blackbird`, the exact GPUI pins and the vendored
  `gpui-pre-linux` patch for free (§3). This is the one decision that needs the owner (§11).

---

## 1. Goals and non-goals

### Goals

1. Native GPUI app, no webview, no Node toolchain. One `cargo run`.
2. Visual parity with xxplorer's Dark theme: same tokens (`Palette::new(Scheme::MkitDark, …)`),
   fonts (`blackbird::fonts`, Xcalibur Inter + Xcalibur OpenMono),
   client-side decorations (`blackbird::csd`), widgets (`blackbird::widgets`, `blackbird::bb`) and
   mkit components. No hard-coded chrome colours — read the `Palette` global, as xxplorer does.
3. Feature parity with today's README: three panes, every key in the `?` table, search, filters,
   star/save/read, OPML, settings (still only two), context menus on feeds/folders, HN comment
   tree with collapsible bars, narrow-window single-column layout.
4. Runs on macOS (the owner's laptop) and Linux/KWin (freya), like xxplorer.
5. Faster than the webview: cold start < 300 ms to first frame, list scrolling at display rate with
   10k+ articles (`uniform_list`).

### Non-goals

- New features beyond what the mockup shows. Ideas go to §12.
- Mobile. The Tauri-mobile path is dropped for good.
- A browser demo build. Screenshots come from the app itself (§9).

---

## 2. What we take from xxplorer

| xxplorer has | rssterm uses it for |
|---|---|
| `blackbird::Palette`, `Scheme::MkitDark` ("Dark" in xxplorer's Settings) | Theme, default. Other schemes stay selectable (§6.1). |
| `blackbird::fonts::load` (Xcalibur Inter, Xcalibur OpenMono, bundled) | All text. Inter for UI and reader prose, OpenMono for counts, ages, paths, code, key hints. |
| `blackbird::csd` (rounded window, shadow, edge resize) and `widgets::window_control` | Window frame on Linux; native traffic lights on macOS (unified toolbar, like xxplorer's Mac layout). |
| `widgets::sidebar_row`, `section_label`, `icon_button`, `empty_state`, `tip`, `command_tip` | Sidebar, toolbar buttons, empty filters, tooltips with shortcuts. |
| `bb::button`, `bb::chip`, `bb::progress`, `bb::status_dot` | Reader actions, unread chips, sync progress, unread/read dots. |
| mkit `search-field`, `breadcrumbs`, `segmented-control`, `context-menu`, `dialog`, `text-field`, `form-layout`, `select`, `switch`, `slider`, `key-hint`, `tooltip`, `split-pane`, `inline-alert` | Search, toolbar path, layout switcher, right-click menus, Add Feed / Rename / Settings, keyboard help. |
| `xx-ui/src/settings_pane.rs` layout (pane with its own sidebar over a dimmed window) | Settings, replacing the `$ set` prompt. |
| `xx-ui/src/shell/list_view.rs` (header row, sort chevron, `uniform_list`, `w_full` rows) | The article table. |
| `xx-ui/src/shell/rich_preview.rs` (pulldown-cmark → GPUI elements) | Starting point for the article renderer (§5.1). |
| `xx-ui/src/keymap.rs` | Keymap table that also generates the help overlay — same rule as today: a binding cannot exist without appearing in `?`. |
| `plan.md` §2.2 "Known GPUI facts" | Inherit wholesale: `w_full` rows in `uniform_list`, never chain two `.hover()`, `+ use<>` on row builders, no letter-spacing, `open_url` not `open_with_system`, explicit `WindowDecorations::Client` on KWin. |

---

## 3. Where the code lives

**Recommended: move into the xcalibur workspace.**

```
xcalibur/
  Cargo.toml              add "rssterm/crates/*" to members; reuse gpui/mkit/blackbird pins
  crates/gui/blackbird/   + tint_backgrounds, moved up from xxplorer's xx-ui (§6.1)
  rssterm/
    plan.md  plan-gpui.md  README.md  AGENTS.md  justfile
    design/               rssterm-dark.html (this mockup), Dark tokens inlined as CSS variables
    crates/
      rss-core/           headless: db, sync, opml, settings, models, error, hn  (from src-tauri/src)
      rss-html/           headless: sanitized HTML → Doc block model (§5.1)
      rss-ui/             GPUI views; the only library crate that depends on gpui/mkit/blackbird
      rssterm/            binary: bootstrap, single instance, menus, window state
```

Why: `blackbird` lives in xcalibur and uses `workspace = true` dependencies; the GPUI family must
resolve to one source with `=` pins; and Linux needs xcalibur's `[patch.crates-io]` for
`gpui-pre-linux`. A standalone repo would have to duplicate all three and keep them in step by hand.

**Alternative: stay standalone** in `~/projects/rssterm`, depend on
`blackbird = { git = "ssh://git@github.com/s4njee/xcaliburv2", rev = … }`, and copy the GPUI pins
and the Linux patch. Workable for macOS-only builds; costs a manual bump every time xcalibur moves.
History is kept either way (`git subtree add` or `git filter-repo` into xcalibur).

Toolchain: xcalibur's `rust-toolchain.toml` (Rust ≥ 1.100, edition 2024). rss-core moves from
edition 2021 to 2024 as part of G1.

---

## 4. Architecture

```
┌──────────────────────────── rssterm (GPUI) ─────────────────────────────┐
│ rss-ui                                                                  │
│   Workspace (Entity) ── Sidebar ── ArticleTable ── Reader ── StatusBar  │
│        │                                   ▲                            │
│   AppModel (Entity): folders, feeds, counts, filter, search, selection, │
│        │            mode, sync status, settings                         │
│        │ calls                              │ cx.notify() per batch     │
│ ───────┼────────────────────────────────────┼────────────────────────── │
│ rss-core                                    │                           │
│   Repo (rusqlite, own thread) ◄─────────────┤                           │
│   Sync engine (tokio runtime on a side thread) ── async-channel<SyncEvent>
│   rss-html: Doc model, cached per article                               │
└─────────────────────────────────────────────────────────────────────────┘
```

- **Store → `AppModel` entity.** `store.svelte.ts` (907 lines) becomes one `Entity<AppModel>`
  holding the same state; views observe it. Optimistic toggles stay: mutate the model, write in the
  background, roll back and toast on error.
- **Commands → plain functions.** Each of the 28 `#[tauri::command]`s is already a thin wrapper
  over `db.with(|conn| repo::…)`. They become methods on `rss_core::Api`, called from
  `cx.background_spawn`, results applied with `this.update(cx, …)`.
- **Events → channel.** `sync/mod.rs` takes an `async_channel::Sender<SyncEvent>` instead of
  `AppHandle`; the UI drains it on the foreground executor and batches to ≤ 1 notify per frame
  (xxplorer §4.2). `SyncEvent` = today's four `sync:*` events as an enum.
- **Async runtime.** reqwest needs tokio: one multi-thread tokio runtime on a side thread, owned by
  rss-core, used only by sync and HN fetching. GPUI's executors never block on it.
- **DB.** `Db` already serialises through a mutex; calls run on GPUI's background executor. No
  schema change is required for the move.

### Tauri → GPUI mapping

| Today | GPUI |
|---|---|
| `tauri::Builder`, `setup` | `Application::new().run(|cx| …)` in `rssterm/src/main.rs` |
| `app_data_dir()` | `dirs::data_dir()/rssterm` (same path on macOS: keep the DB where users have it) |
| `tauri_plugin_window_state` | Save `WindowBounds` to `ui_state` on close, restore on open |
| `tauri_plugin_opener` | `cx.open_url(url)` |
| `tauri_plugin_dialog` (OPML import/export) | `cx.prompt_for_paths` / `cx.prompt_for_new_path` |
| `menu.rs` (Tauri menus) | `cx.set_menus(…)` with GPUI actions (macOS); in-window menu on Linux like xxplorer's `menubar.rs` |
| `emit("sync:…")` | `SyncEvent` over `async-channel` |
| CSP + webview sanitising | Gone — there is no webview. ammonia stays as the ingest gate (§5.1). |
| `NarrowLayout.svelte` media query | `window.viewport_size()` in `Workspace::render`; < 900 px → single column |

---

## 5. Hard parts (spike first, in G0)

### 5.1 Rendering article HTML without a webview — the big one

The reader shows publisher HTML today. GPUI has no HTML engine.

Plan: keep ammonia sanitising at ingest (unchanged storage), then convert to a small block model in
a headless crate `rss-html` when an article opens:

```rust
enum Block { Heading(u8, Inlines), Para(Inlines), Quote(Vec<Block>), Code { lang, text },
             List { ordered, items: Vec<Vec<Block>> }, Image { src, alt }, Rule, Table(..) }
enum Inline { Text(String), Em, Strong, Code(String), Link { href, children }, Break }
```

Parse with `html5ever`/`scraper`, map anything unknown to its text. Render with GPUI `StyledText`
+ `InteractiveText` for links (xxplorer's `rich_preview.rs` already does this for Markdown). Cache
the `Doc` per article id. Unit-test the converter against the HTML fixtures in `repo_tests.rs` and a
corpus of real feeds (HN, Lobsters, Rust Blog, GitHub Blog, Cloudflare).

### 5.2 Remote images in articles

Spike whether `img(url)` in gpui-pre 0.3.5 fetches over HTTP (it needs an `HttpClient` on the app).
If not: fetch through rss-core's reqwest, decode with `image`, hand GPUI `RenderImage`, LRU-cache
on disk under the data dir. Lazy: only images scrolled into view.

### 5.3 Selecting and copying reader text

GPUI has no built-in selection across text elements. Options: (a) per-block selectable text
following mkit's text-input how-to, (b) one `y` binding that copies the article URL / `Y` copies the
plain text, (c) both. Spike (a); ship (b) regardless.

### 5.4 Variable-height rows

`uniform_list` wants one row height. The mockup's article table is single-line (title ellipsised,
feed and age in columns), which fits. The HN comment tree is variable height: render it in the
reader's normal scroll view (comment counts are hundreds, not 100k), not a `uniform_list`.

### 5.5 Key sequences and modes

`gg` → GPUI keystroke sequence `"g g"`; `G` → `shift-g`. Two key contexts: `ArticleList`
(NORMAL) and `SearchField` (INSERT). The mode chip in the status bar reads which context has focus.
`space`/`shift-space` page the reader's `ScrollHandle`.

---

## 6. Design specification

Source of truth: `design/rssterm-dark.html` (static, hi-fi, interactive states) plus the
`MkitDark` palette in `crates/gui/blackbird/src/theme.rs`, which the mockup inlines as CSS
variables. Values below are design pixels; everything goes through `blackbird::scale`. Reference
screenshots: xxplorer's `design/mac/dark-*.webp`.

### 6.1 Theme

- Default scheme **Dark** (`Scheme::MkitDark`, from OpenCode's desktop app): greys `#080808`
  canvas/sidebar, `#161616` panel, `#1b1b1b` alt row, `#242424` raised/controls, `#2e2e2e` active,
  `#3a3a3a` selected; borders `#2d2d2d`/`#292929`; text `#fafafa` → `#dbdbdb` → `#aeaeae` →
  `#808080` → `#5c5c5c`.
- Accent **Red** `#e5484d`, xxplorer's preset from `settings_pane.rs` `PRESETS`, applied the
  way xxplorer applies a picked colour: `Palette::new(Scheme::MkitDark, …).with_accent([0xe5,
  0x48, 0x4d])`. That sets accent, accent text and focus to `#e5484d`, `accent_tint` to 10 %, and
  `on_accent` to black (`text_on` picks it: 5.4:1 against white's 3.9:1). It is the default for
  rssterm's Settings → Accent colour; the other presets and a custom colour stay available, as in
  xxplorer. High contrast keeps its own accent.
- Background **Red**: xxplorer's Settings › Appearance › Background (`appearance.tint`, added
  in xcalibur `2a7f19a0`). It is applied to the tokens before mkit's theme is built, so every
  surface agrees. Backgrounds go to 45 % of the theme's brightness and borders keep theirs. Both
  lean toward hue 0° by a quarter of the grey at most, and never more than 2 levels of 255:
  canvas/sidebar `#050303`, panel/app `#0c0909`, alt row `#0e0b0b`, controls/raised `#120f0f`,
  active/track `#171414`; borders `#2f2c2c`, subtle `#2b2828`, row `#262323`. Not tinted:
  `bg_control_selected`, `border_strong`, text and the accent. The light and high-contrast themes
  ignore it. xxplorer's `tint_backgrounds` lives in `xx-ui/src/theme.rs`, not in `blackbird`:
  G0 moves it into `blackbird::theme` (with its test) so rssterm and xxplorer share one copy. The
  other tints (Theme's own, Neutral, Blue, Violet, Green, Teal, Brown) stay selectable.
- Fonts: Xcalibur Inter (UI, prose) and Xcalibur OpenMono (data), both from `blackbird::fonts`.
- Not dense: 28 px rows, no stripes, `radius_panel` 10, `radius_control` 6, 48 px toolbar.
- Other schemes stay selectable in Settings → Appearance exactly as in xxplorer (System, Metal
  Light, Blackbird, macOS, high contrast); no rssterm-specific palette code.
- Unread dot: `accent`. Read: nothing (title drops to `text_faint`). Starred: `status_warn` ★.
  Saved: `rate_up` ↓. Sync error: `status_error` dot on the feed row. Selected row: red tint
  (`accent_tint`, 14 % while the list has focus) with a 2 px `accent` bar on its left edge.

### 6.2 Layout (1420 × 900 default, min 700 × 600 as today)

| Region | Spec |
|---|---|
| Sidebar | 232 px, full height, flush on `bg_sidebar` (`#050303` with the Red tint), no panel of its own. Top 48 px: window buttons (traffic lights on macOS, csd controls on Linux) + icon buttons (toggle sidebar, add feed). Section headings in sentence case, 13/600 `text_primary` (`Views`, `Folders`, `Sync`, `Subscriptions`). Rows 26 px, 13/400 `text_secondary` with an 16 px line icon; hover `bg_control`, current `bg_control_active`. Folders disclose; feeds indent 14 px. Unread counts OpenMono 11.5 `text_faint`, right-aligned. **Sync** shows "Synced 2m ago" with a thin `bg_track` bar like xxplorer's disk bar under *Root*. |
| Content panel | Fills the rest with a 6 px margin top/right/bottom, `bg_panel`, 1 px `border_window`, `radius_panel` 10. Holds toolbar, panes and status bar. |
| Toolbar | 48 px, bottom `border_subtle`. Left: ↑ (up to folder), ‹ › history, breadcrumb with icons (`⌂ All feeds / ▢ dev / Hacker News`, last segment 600 `text_primary`). Right: segmented control (3 panes / list + reader / reader only) on `bg_control`, search field 190 px ("Search Hacker News", `/` hint), Refresh text button with icon, `…`. |
| Article table | 540 px default, resizable 360–760 with a 1 px `border_subtle` divider. Header 28 px: `Title ▾`, `Feed`, `Age` in 12/600 `text_secondary`, sentence case. Rows 28 px, inset 6 px with `radius_chip` on the selected row. Unread: dot + 13/500 `text_primary`. Read: 13/400 `text_faint`. Feed column `text_muted`, age column OpenMono `text_faint` right-aligned. Scrollbar thin `border_strong` thumb. |
| Reader | Same panel, left border. Content max 700 px, padding 36/48. Path line OpenMono 11.5 `text_faint`. H1 Inter 26/600/1.25 `text_primary`. Meta OpenMono 12 `text_muted`. Actions: outline buttons 28 px (`bg_control`, `border_control`, `radius_control`) with key hints; Star filled `status_warn` when on. Body Inter 15/1.7 `text_body`; h2 17/600; blockquote 2 px `accent` bar, `text_secondary`; inline code OpenMono 13 on `bg_control`; links `accent_text`. |
| HN comments | Header "242 comments" 15/600 + "view on HN ↗" link. Each comment: author OpenMono 12 `text_secondary`, age `text_faint`, body 14/1.6 `text_body`. Replies indent 16 px behind a 2 px `border_default` bar that collapses the subtree on click; hover turns it `accent`; collapsed shows `[+N]` chip. |
| Status bar | 28 px, top `border_subtle`. Left: mode chip (`NORMAL` on `accent_tint`/`accent_text`, `INSERT` on `rate_up_tint`), then the path as xxplorer's `/ › dev › Hacker News`. Right: `3 of 1,747 · 1,745 unread · synced 2m ago`, then key hints (mkit `key-hint`: `j` `k` move, `o` open, `s` star, `?` help). |

### 6.3 Overlays

All centred panes over a dimmed window (`shadow_modal`, `radius_panel`), like xxplorer's Get Info
and Settings:

- **Add feed** — `dialog`: URL field (autodiscovery hint below), folder `select`, then the
  discovered feed card (title, URL, item count) before Subscribe. Replaces the `$ add` prompt.
- **Settings** — pane with its own sidebar: Appearance (theme, accent colour, scale),
  Sync (interval `select`), Storage (retention `select`, with the "prunes N now" `inline-alert`),
  Keyboard (read-only table). Still only two real settings plus xxplorer's appearance ones.
- **Help** (`?`) — two-column key table generated from the keymap.
- **Context menu** on feeds/folders — `context-menu` with `key-hint`s: Mark read, Refresh,
  Rename…, Move to ▸, Unsubscribe (danger).
- **Toasts** — sync errors and undo for mark-feed-read (`M`).

### 6.4 Narrow window (< 900 px)

Sidebar collapses to a 44 px rail (icons + total unread), list and reader become one column with a
‹ back in the toolbar, as `NarrowLayout.svelte` does today.

---

## 7. Keyboard

Unchanged from the README table; additions only where macOS/Linux users expect them:
`⌘F`/`Ctrl+F` = `/`, `⌘R`/`F5` = `r`, `⌘,` = `,`, `⌘[`/`⌘]` history, `y` copy link, `Y` copy text.
One `keymap.rs` table drives bindings, menus, tooltips (`command_tip`) and the help overlay.

---

## 8. Milestones

Each ends with `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test` green.

| | Scope | Exit criteria |
|---|---|---|
| **G0 — spikes (3–4 days)** | 5.1 HTML→Doc on 50 real articles; 5.2 remote images; 5.3 selection; blackbird building on macOS and freya; move xxplorer's `tint_backgrounds` into `blackbird::theme` | `spikes/*/RESULTS.md` with a go/no-go each; screenshots of a rendered article |
| **G1 — headless core (2 days)** | Move `src-tauri/src/{db,sync,opml,settings,models,error}` to `rss-core`; replace `AppHandle` emitter with `SyncEvent` channel; edition 2024. **Tauri app keeps working on top of rss-core** during the move. | All existing repo tests pass in rss-core; Tauri app unchanged for users |
| **G2 — shell (1 week)** | Window + csd, sidebar, toolbar, article table, status bar, `AppModel`, filters, unread counts, j/k/gg/G, live sync updates | Browse a real DB at 144 Hz with 10k articles; counts match Tauri build |
| **G3 — reader (1 week)** | rss-html renderer, images, actions, open in browser, space paging, HN comment tree + collapse | Side-by-side with Tauri on the 50-article corpus; no blank articles |
| **G4 — editing and overlays (1 week)** | Search/INSERT mode, Add feed + autodiscovery, context menus, rename/move/unsubscribe, OPML import/export, Settings pane, Help, toasts, window state | Every README feature reachable by keyboard and mouse |
| **G5 — narrow layout, menus, themes (3 days)** | <900 px layout, macOS menu bar, Linux in-window menu, the other schemes (Metal Light, Blackbird, macOS, high contrast) | Screenshot set in every scheme; Dark is the reference |
| **G6 — cutover (2 days)** | Delete `src/`, `index.html`, `package*.json`, `pnpm-*`, `vite`/`svelte` configs, `src-tauri/`, `scripts/screenshots.mjs`; new README + screenshots; CI on macOS + Linux | One binary, no Node; dogfood a week before tagging |

Total: roughly 5–6 weeks of evenings-and-weekends pace; G0 decides whether 5.1 needs more.

**G0 status (17 Dec 2026): go on all three spikes.** The spike crate is `xcalibur/rssterm/spikes`
(branch `rssterm-g0`); its `README.md` links each spike's `RESULTS.md`:

- **5.1:** 50 of 50 articles convert with all their text, in under 0.6 ms each.
- **5.2:** `img(url)` works once rssterm installs its own HTTP client. 21 of the 24 corpus images
  load; the 3 that don't are AVIF, a follow-up.
- **5.3:** drag-selection across blocks and `cmd-c` pass 9 headless checks.
- **Tint:** `tint_backgrounds` now lives in `blackbird::theme` as `Palette::with_tint`.

What the spikes added to G2/G3:

- Inter Italic for `<em>`;
- AVIF decoding in the HTTP client;
- lazy image loading;
- word/line selection and auto-scroll while dragging.

**G1 status (20 Dec 2026): done**, on the rssterm branch `gpui-g1`.

- **Where rss-core lives:** `crates/rss-core`, in this repo for now. The repo root is a Cargo
  workspace holding rss-core and `src-tauri`; the Tauri app depends on rss-core by path. §11's
  monorepo question was settled at G2: standalone.
- **What moved:** db, sync, opml, settings, models and error (with hn), now edition 2024.
- **Sync events:** sync reports `rss_core::models::SyncEvent` on an `async_channel`.
  `sync::run_scheduler` is a plain future the shell spawns.
  `src-tauri/src/lib.rs` re-emits each event under its old `sync:*` name, so the frontend is
  unchanged.
- **Tests:** all 90 existing tests pass in rss-core, plus 4 new channel tests against a local feed
  server.
- **The app:** the debug `.app` builds and syncs the 8 starter feeds into the UI.
- **Fixed along the way:** `repo::feed_url_key` left out the port, so the same path on two ports
  of one host counted as one subscription. It now keeps any port that isn't the scheme's default.

**G2 status (20 Dec 2026): done**, on the rssterm branch `gpui-g2`.

- **Where it lives:** standalone, in this repo (§11 decision 1). The workspace adds
  `crates/rss-ui` (views and `AppModel`) and `crates/rssterm-gpui` (the binary). The binary takes
  the name `rssterm` at G6, when the Tauri package gives it up. The root `Cargo.toml` pins
  gpui-pre 0.3.5, mkit and blackbird (xcalibur `main`, 949bea8) by git, and applies xcalibur's
  `gpui-pre-linux` patch the same way. `rust-toolchain.toml` moves the whole workspace to 1.100.1.
- **The background tint:** `Palette::with_tint` is still only on xcalibur's `rssterm-g0` branch,
  so `rss-ui/src/theme.rs` carries a copy of its maths. A test checks it against the mockup's
  colours. Delete the copy when the blackbird pin moves past it.
- **What works:**
  - the window: Mac frame, with blackbird's csd on Linux;
  - the sidebar: Views, folders that collapse, feeds with badges, error dots and unread counts,
    and the Sync section with its bar;
  - the toolbar: up, breadcrumbs, Refresh, and an "unread only" chip;
  - the article table, drawn with `uniform_list`;
  - a reader header (path, title, meta);
  - the status bar: mode chip, path, `n of N · unread · synced`, key hints;
  - the keys `j k ↓ ↑ gg G home end u r ⌘R F5 m s d o ⌘↑ ⌘⇧S ⌘Q`;
  - live sync: start-up sync after 5 minutes, the scheduler, `r`.
  - Opening an article reads it, as in the Tauri app. The model shares the Tauri app's `ui_state`
    keys, so either app reopens where the other left off.
- **Ordering:** the model sends all its database work through one queue. A write and the read
  after it (star, then show Starred) can't pass each other; a test caught that race.
- **Acceptance:**
  - **10,000 articles:** `headless perf` moves with `j` through 600 rows at a median frame of
    1.7 ms and a worst of 3.1 ms (the 144 Hz budget is 6.9 ms). `G`/`gg` frames take 1.7 ms. The
    whole list reloads in 9 ms.
  - **Counts:** both apps count with the same rss-core SQL. The model tests hold every optimistic
    count against the database after each change.
  - **A real run:** against a copy of the G1 database, the app synced all 8 feeds at launch with
    no errors.
  - **Tests:** 13 in rss-ui (theme, format, assets, and 8 against an in-memory database through
    the model and a real window's keys), stable over 50 scheduling seeds.
- **Left for later:**
  - the toolbar's history, segmented control and search field (G3, G4);
  - resizing the list (G5);
  - the full reader (G3).
  - The sidebar's Unread view is the All filter with `u` on, since rss-core has no Unread
    filter.

---

**G3–G5 implementation.** The native reader port uses the G0 HTML parser and selection
prototype. The app includes lazy images with bounded AVIF decoding, Hacker News replies, search,
feed discovery and management, settings, OPML, and responsive panes, with the data path shared
with Tauri v1. Settings includes appearance presets, a custom accent and background tints,
a keyboard reference, sync interval, and a preview of the number of articles eligible for
pruning. The backlog's full-text toggle and optional Dock badge are available in GPUI.
The `g f` picker reaches views, folders and feeds. `F10` opens the app menu, and
`g m` opens the current scope's menu. Escape returns from the narrow reader to the list,
and Enter toggles a focused Hacker News reply group.

**G6 source cutover.** GPUI builds as `rssterm` and is the target for CI, packaging, and
documentation. The Tauri shell and its Node toolchain were removed from the checkout.
The app bundle script and notarizing release workflow are in place. The release still
requires a week of routine use before tagging and a signed, notarized artifact.

Native verification passed 126 tests and strict Clippy on macOS and on Linux. An isolated
KWin session on freya synced all eight starter
feeds and cached 175 articles. The native converter produced reader blocks for all 50 samples
from that database. A follow-up native capture rendered ten articles each from Hacker News,
GitHub Blog, Rust Blog, Mozilla Hacks and Cloudflare Blog. All 50 showed visible body
content. Opt-in extraction cached three Hacker News article pages while the GitHub
Blog articles kept their feed bodies. The optimized macOS build was packaged locally as an
ad-hoc signed ZIP, and its app passed signature verification after extraction. The Linux
app also produced the narrow-window view and all eight
appearance captures in [the screenshot set](docs/screenshots/gpui/themes). The app reopened
with its saved narrow window size in the isolated Wayland session.

The cutover build opened a database created from the archived Tauri schema in an isolated
Wayland session. Migration from v3 to v4 preserved its folder, subscription, article body,
read, starred and saved flags, and preferences. The macOS offscreen reader also rendered
the migrated fixture.

In an isolated Linux X11 session, `g f` selected a subscription and `g m` opened its
feed menu. Selecting **Mark feed read** cleared that feed while six articles in other
feeds remained unread. A keyboard-only Add Feed run discovered the RSS alternate on a
local fixture page, confirmed the preview with Enter, cached the first article, and
switched the view to the new feed.

The optimized macOS cutover benchmark measured 4.39 ms median and 27.68 ms at the 99th
percentile across 600 navigation frames with 10,000 seeded articles. The debug run
measured 4.93 ms median and 34.12 ms at the 99th percentile. The optimized list reload
took 19.05 ms after clearing a search that hid every row. The revised benchmark waits
for the rows before stopping the timer. These runs shared the machine with other work.

Cargo resolves `serde_json` 1.0.157 through a local manifest patch for
`mkit-core`. Remove the patch when the upstream pin accepts the fixed release.
[serde_json advisories](https://crates.io/crates/serde_json/security)

The dependency check reports a maintenance advisory for `chrono`, which GPUI also uses.
[RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)

## 9. Testing and CI

- rss-core: all current repo tests move as is; add `SyncEvent` channel tests.
- rss-html: golden tests (HTML in → `Doc` debug out) over the corpus.
- rss-ui: GPUI `test-support` tests for `AppModel` (filters, optimistic rollback, key sequences),
  as xxplorer does on Linux.
- Screenshots: a `--demo` flag that opens an in-memory DB seeded from today's `demo.ts` fixtures
  (ported to Rust), then capture with `screencapture -l` (macOS) / `spectacle -b -n -a` (KWin).
- CI: drop the `frontend` (svelte-check) job; `backend` becomes `cargo` on macOS and Ubuntu
  (Wayland/X11 deps for gpui), keep `cargo audit`. If moved into xcalibur, use its CI recipes.

---

## 10. Risks

| Risk | Mitigation |
|---|---|
| HTML fidelity is worse than a browser (tables, embeds, odd markup) | Block model with text fallback; "open original" is one key away; corpus tests |
| No text selection in the reader at first | `y`/`Y` copy bindings; selection spike in G0 |
| mkit components are `implementation_in_progress` | Same policy as xxplorer: fix upstream, local `[patch]` while in review |
| gpui-pre pin moves under xcalibur | Living in the monorepo means bumps are tested against rssterm too |
| Users' existing DB path | Keep Tauri's `com.sanjee.rssterm` data dir; open the same `rssterm.db` |

---

## 11. Decisions needed

1. **Monorepo or standalone** (§3). **Decided 20 Dec 2026: standalone.** rssterm stays in its
   own repo and pins blackbird, mkit and gpui by git (G2 status, §8).
2. **Terminal flavour.** **Decided 20 Dec 2026: as the mockup.** Inter for prose and titles, as
   in xxplorer. OpenMono for data, the mode chip and the key hints.

Decided 17 Dec 2026: the accent is xxplorer's Red preset with a red-tinted selected row, and the
background is xxplorer's Red tint (§6.1).

## 12. Later (not in this plan)

Feed favicons, per-feed colour labels, a command palette
(`⌘K`, mkit `command-palette`), split reader for comparing articles.
