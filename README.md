<div align="center">

# rssterm

**A keyboard-first, local-first RSS reader. Native Rust, drawn on the GPU.**

[![CI](https://github.com/s4njee/rssterm/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/s4njee/rssterm/actions/workflows/ci.yml)
[![Rust 1.100.1](https://img.shields.io/badge/rust-1.100.1-e5484d?logo=rust&logoColor=white)](rust-toolchain.toml)
[![UI: GPUI](https://img.shields.io/badge/UI-GPUI-e5484d)](https://www.gpui.rs)
[![Storage: SQLite](https://img.shields.io/badge/storage-SQLite-003b57?logo=sqlite&logoColor=white)](crates/rss-core/src/db)
[![Platforms: macOS and Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Linux-2e2e2e)](#getting-started)
[![Status: alpha](https://img.shields.io/badge/status-alpha-f2cf76)](#status)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-2e2e2e)](#licence)

[Features](#features) · [Screenshots](#screenshots) · [Getting started](#getting-started) · [Keyboard](#keyboard) · [Development](#development)

<img src="docs/screenshots/gpui/all-feeds.png" alt="rssterm in its dark theme: folders and feeds on the left, the article list in the middle, the open article on the right" width="100%">

</div>

rssterm keeps your feeds and articles in a SQLite database on your own machine. There is no
account and no server, and everything it has synced stays there when you are offline.

## Status

rssterm is moving from a Tauri + Svelte app to a native one built on
[GPUI](https://www.gpui.rs). Both live in this repository, share the same Rust core and read
the same database, so you can switch between them.

| | GPUI app | Tauri app |
|---|:---:|:---:|
| Feeds, folders and unread counts | ✅ | ✅ |
| Star, read later, read / unread, unread only | ✅ | ✅ |
| Background sync | ✅ | ✅ |
| Article text and Hacker News comments | planned (G3) | ✅ |
| Search | planned (G4) | ✅ |
| Add, rename, move and remove feeds | planned (G4) | ✅ |
| OPML import and export | planned (G4) | ✅ |
| Settings and help overlay | planned (G4) | ✅ |

In the GPUI app, the reader pane shows an article's title and details for now; <kbd>o</kbd>
opens the original in your browser. The full plan and its milestones are in
[plan-gpui.md](plan-gpui.md).

## Features

- **Keyboard first.** Vim-style movement, with the common keys shown in the status bar.
- **Fast.** With 10,000 articles, moving through the list draws a frame in a median of 1.7 ms
  ([how it was measured](plan-gpui.md#8-milestones)).
- **Three panes.** Feeds and folders, a single-line article list, and the reader.
- **RSS, Atom and JSON Feed**, normalised as they arrive.
- **Polite sync.** Every 15 minutes by default, with conditional requests so an unchanged feed
  costs one `304`, and backoff for feeds that keep failing.
- **Bounded storage.** Articles are pruned 90 days after you *read* them, never by publication
  date. Starred, saved and unread articles are always kept.
- **Sanitised in Rust.** Feed HTML is cleaned before it is stored.

## Screenshots

The GPUI app in its dark theme, showing real articles synced from the starter feeds.

**One feed.** The breadcrumb and the status bar both show where you are.

<img src="docs/screenshots/gpui/feed.png" alt="The Rust Blog feed, opened from the languages folder" width="100%">

| Unread only, in a folder | Starred |
|---|---|
| <img src="docs/screenshots/gpui/unread.png" alt="The engineering folder filtered to unread articles"> | <img src="docs/screenshots/gpui/starred.png" alt="Starred articles from several feeds"> |

## Getting started

There are no packaged releases yet, so you build from source. You need
[rustup](https://rustup.rs), which installs the pinned Rust version by itself. On macOS you also
need the Xcode command line tools.

```sh
git clone https://github.com/s4njee/rssterm.git
cd rssterm
cargo run --release -p rssterm-gpui
```

The first build compiles GPUI and takes several minutes. On first launch rssterm subscribes to
eight technology and programming feeds and syncs them.

macOS is where the GPUI app is developed and tested. Linux (Wayland and X11) is a target, but
CI does not cover it yet.

<details>
<summary><b>Running the Tauri app</b></summary>

<br>

This is the feature-complete version until the GPUI app catches up. It also needs Node.js 22.

```sh
npm install
npm run tauri dev
```

To build a release `.app` and `.dmg`:

```sh
npm run tauri build
```

Its interface also runs in a plain browser on fixture data, with no Rust and no network. Run
`npm run dev` and open <http://localhost:1430>.

</details>

### Where your data lives

| Platform | Database |
|---|---|
| macOS | `~/Library/Application Support/com.sanjee.rssterm/rssterm.db` |
| Linux | `~/.local/share/com.sanjee.rssterm/rssterm.db` |

Set `RSSTERM_DATA_DIR` to point the GPUI app at another folder.

## Keyboard

These are the GPUI app's keys. They are defined in one table,
[keys.rs](crates/rss-ui/src/keys.rs).

| Key | Action |
|---|---|
| <kbd>j</kbd> / <kbd>k</kbd> or <kbd>↓</kbd> / <kbd>↑</kbd> | next / previous article |
| <kbd>g</kbd> <kbd>g</kbd> / <kbd>G</kbd> or <kbd>Home</kbd> / <kbd>End</kbd> | first / last article |
| <kbd>o</kbd> | open the original in your browser |
| <kbd>s</kbd> | star |
| <kbd>d</kbd> | save for later |
| <kbd>m</kbd> | mark read / unread |
| <kbd>u</kbd> | show unread only |
| <kbd>r</kbd>, <kbd>⌘R</kbd> or <kbd>F5</kbd> | refresh all feeds |
| <kbd>⌘↑</kbd> | up to the folder |
| <kbd>⌘⇧S</kbd> | show / hide the sidebar |
| <kbd>⌘Q</kbd> | quit |

The Tauri app adds <kbd>/</kbd> to search, <kbd>a</kbd> to add a feed, <kbd>,</kbd> for
settings, and <kbd>?</kbd> for its full list.

## Development

### Layout

```
crates/
  rss-core/        headless core, shared by both apps: database, sync, OPML, settings
  rss-ui/          the GPUI views, model, keys and theme
  rssterm-gpui/    the GPUI binary, and the headless screenshot and timing example
src-tauri/         the Tauri shell over rss-core
src/               the Svelte frontend
design/            mockups and the original design handoff
```

The dark theme and its widgets come from
[blackbird](https://github.com/s4njee/xcaliburv2) and [mkit](https://github.com/s4njee/mkit),
pinned by commit in [Cargo.toml](Cargo.toml).

### Checks

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
npm run check
```

### Screenshots and frame times

On macOS, the headless example draws the real window offscreen. It writes to the database it is
given, so use a seeded folder or a copy, never your own.

```sh
cargo run --release -p rssterm-gpui --example headless -- seed /tmp/rss10k 10000
cargo run --release -p rssterm-gpui --example headless -- shot /tmp/rss10k shot.png 4
cargo run --release -p rssterm-gpui --example headless -- perf /tmp/rss10k
```

### Design notes

- **Article identity.** Articles are keyed by the feed's own `<guid>` or `<id>`. Entries with
  neither are hashed from their content, so they don't look new on every sync. An edited article
  never comes back as unread or loses its star.
- **Unread counts** are SQL aggregates computed in one place, so the sidebar and the status bar
  can't disagree.
- **Retention counts from when you read an article**, so subscribing to a feed with a long
  backlog doesn't delete what you just read.
- **Two settings, on purpose:** the sync interval and the retention window.
  [settings.rs](crates/rss-core/src/settings.rs) sets the bar a third would have to clear.

## Licence

MIT
