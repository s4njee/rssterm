# rssterm

A keyboard-first RSS reader with a terminal aesthetic. Local-first: your feeds
and articles live in SQLite on your machine, and everything you have already
synced reads fine offline.

Built with **Rust + Tauri 2** and **Svelte 5**.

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
- **Two settings**, and only two. See `src-tauri/src/settings.rs` for the bar a
  third has to clear.
- Feed HTML is **sanitized in Rust before it is stored**, so no third-party
  script ever reaches the webview.

## Keybindings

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

## Development

```sh
npm install
npm run tauri dev
```

The dev server runs on **1430** (Tauri's default 1420 is often taken). It is set
in both `vite.config.ts` and `build.devUrl` in `src-tauri/tauri.conf.json` —
change both together.

To work on the UI without subscribing to real feeds, seed the database with the
demo data from the design handoff:

```sh
RSSTERM_SEED=1 npm run tauri dev
```

The seed only applies to an empty database, and only in debug builds.

### Checks

```sh
npm run check                      # svelte-check
cd src-tauri && cargo test         # unit tests
cd src-tauri && cargo clippy --all-targets
cd src-tauri && cargo fmt --check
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
    components/
src-tauri/src/        Rust backend
  commands.rs         the IPC surface
  db/                 schema, migrations, repository, dev seed
  sync/               fetch (conditional GET), parse, sanitize
  opml.rs             OPML import/export
  settings.rs         the two settings, and the bar for a third
  menu.rs             native menu (Settings, Import/Export OPML)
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
- The handoff's headline "55 unread" does not reconcile with its own per-feed
  numbers, which sum to 57. The seed follows the per-feed numbers.

## Licence

MIT
