# rssterm

A keyboard-first RSS reader with a terminal aesthetic. Local-first: your feeds
and articles live in SQLite on your machine, and everything you have already
synced reads fine offline.

Built with **Rust + Tauri 2** and **Svelte 5**.

![rssterm showing the feed sidebar and unread Hacker News articles](rssterm.png?v=2)

> Every screenshot here is the real interface, captured from the browser demo
> against fixture data — see [Try it without installing](#try-it-without-installing).

## Features

- **Three-pane desktop reader** — folders/feeds sidebar, article list, reader.
- **Keyboard-first**, vim-flavoured, with a `NORMAL`/`INSERT` mode line.
- **RSS 0.9x/1.0/2.0, Atom and JSON Feed**, normalized on ingest.
- **Feed autodiscovery** — paste `lobste.rs` and it finds the feed.
- **Star**, **save for later**, and read/unread with live unread counts.
- **Search** across article titles and feed names, and an `--unread` filter.
- **OPML import/export** for moving in and out.
- **Background sync** on a configurable interval (default 15 minutes), with
  conditional GETs so unchanged feeds cost one 304, and backoff for feeds that
  keep failing.
- **Bounded storage** — articles are pruned a retention window after you *read*
  them (default 90 days), never by publication date, so subscribing to a feed
  with a backlog does not delete what you just read. Starred, saved and unread
  articles are kept regardless.
- **Two settings**, and only two. See `crates/rss-core/src/settings.rs` for the bar a
  third has to clear.
- Feed HTML is **sanitized in Rust before it is stored**, so no third-party
  script ever reaches the webview.

## The keyboard

`?` lists every binding, generated from the same table the key handler is
written against — so a binding cannot exist without appearing here.

![The help overlay](docs/screenshots/help.png)

| Key | Action |
|---|---|
| `j` / `k` (or `↓` / `↑`) | next / previous article |
| `gg` / `G` | first / last article |
| `enter` | open in the reader |
| `space` / `shift+space` | page the reader down / up |
| `o` | open the original in your browser |
| `s` | star |
| `d` | save for later |
| `m` | mark read / unread |
| `M` | mark feed read (the whole scope, ignoring any search) |
| `u` | show unread only |
| `r` | refresh all feeds |
| `a` | add a feed |
| `,` (or `⌘,`) | settings |
| `/` | search |
| `esc` | clear search / back |
| `?` | help overlay |

Feeds and folders also have a right-click menu: mark read, refresh, rename,
move between folders, and unsubscribe.

## Search

`/` filters the list across article titles *and* feed names, composing with
whichever filter is active. The list header doubles as the status line — it
shows the query, and the mode line switches to `INSERT` while you type.

![Searching](docs/screenshots/search.png)

## Settings

`,` or ⌘, opens a `$ set` prompt in the same shape as `$ add`, rather than a
preferences window. There are two settings because only two defaults fail
enough people to be worth a permanent knob — 15-minute polling is wrong on a
metered connection, and a retention window *deletes articles*.

Shortening retention prunes immediately and says how many articles went, rather
than doing it quietly at some later launch.

![The settings prompt](docs/screenshots/settings.png)

## Narrow windows

Below 900px the three panes collapse to the single-column layout from the
original design, with a bottom nav and a pushed reader screen. It is the same
components and the same store, so resizing across the breakpoint keeps your
filter, selection and scroll position.

| List | Reader |
|---|---|
| ![Narrow list](docs/screenshots/narrow-list.png) | ![Narrow reader](docs/screenshots/narrow-reader.png) |

## Try it without installing

The frontend runs in a plain browser against an in-memory backend, with no
Rust, no SQLite and no network:

```sh
npm install
npm run dev          # then open http://localhost:1430
```

Everything reaches Rust through a single `invoke` function, so standing in for
that one function is enough to run the whole UI (`src/lib/demo.ts`). It loads
only when Tauri is absent, so it never ships inside the app.

Append `?scene=` to jump straight to a state — `reader`, `search`, `unread`,
`help`, `settings`. That is also how the screenshots above are produced:

```sh
npm run dev              # in one terminal
npm run screenshots      # regenerates docs/screenshots/
```

The script drives the real UI and asserts the viewport it got is the one it
asked for, so the images cannot quietly drift from the interface.

## Development

```sh
npm run tauri dev
```

The dev server runs on **1430** (Tauri's default 1420 is often taken). It is set
in both `vite.config.ts` and `build.devUrl` in `src-tauri/tauri.conf.json` —
change both together. On first launch the app subscribes to eight real
technology and programming feeds. It does not insert fabricated articles.

### Checks

```sh
npm run check                      # svelte-check
cargo test                         # unit tests, from the repo root
cargo clippy --all-targets -- -D warnings
cargo fmt --all --check
```

### Build

```sh
npm run tauri build                # release .app/.dmg
npm run tauri build -- --debug --bundles app   # quick local .app
```

## Layout

```
src/                  Svelte frontend
  app.css             design tokens — the handoff's values, as CSS variables
  lib/
    api.ts            typed wrappers over the Tauri commands
    store.svelte.ts   application state
    keyboard.ts       the global key map
    demo.ts           in-memory backend for the browser demo (dev only)
    components/
crates/rss-core/src/   headless core, shared with the coming GPUI app
  db/                 schema, migrations, repository, first-run defaults
  sync/               fetch (conditional GET), parse, sanitize; progress as SyncEvents
  opml.rs             OPML import/export
  settings.rs         the two settings, and the bar for a third
src-tauri/src/        Tauri shell over rss-core
  commands.rs         the IPC surface
  lib.rs              setup, and SyncEvent → `sync:*` webview events
  menu.rs             native menu (Settings, Import/Export OPML)
scripts/              screenshot generation
design/               the original design handoff — reference only
```

Data lives in `~/Library/Application Support/com.sanjee.rssterm/rssterm.db`
on macOS.

## Design

The UI is a faithful build of the handoff in `design/` — see `design/NOTE.md`.
Colours, type and spacing come from that document's token table and live in
`src/app.css`. Change them there, and only to match a design decision.

## Notes

- **Article identity.** Articles are keyed by the feed's own `<guid>`/`<id>`
  where one exists. `feed-rs` generates an id when a feed omits one, falling
  back to a random UUID with no link or title — which would make an entry look
  new on every sync — so those are hashed from their content instead. Editing
  an article never resurfaces it as unread or drops its star.
- **Unread counts** are SQL aggregates, computed per feed and per folder in one
  place, so the sidebar and top bar cannot disagree.
- **Retention measures from when you read an article**, not when it was
  published. The two are very different for a feed with a backlog.
- **No native dialogs.** This webview implements neither `window.prompt` nor
  `window.confirm`, and they fail in opposite directions — one returns null,
  the other returns *true*. Renames and confirmations use an in-app prompt.

## Licence

MIT
