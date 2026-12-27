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

<img src="docs/screenshots/gpui/themes/dark.png" alt="rssterm in its dark theme: folders and feeds on the left, the article list in the middle, the open article on the right" width="100%">

</div>

rssterm keeps your feeds and articles in a SQLite database on your own machine. There is no
account and no server, and everything it has synced stays there when you are offline.

## Status

The native [GPUI](https://www.gpui.rs) app is the maintained version of rssterm.
It opens the existing SQLite database in place.

The native milestones and their verification are tracked in [plan-gpui.md](plan-gpui.md).
The original Tauri implementation and verification are recorded in [plan.md](plan.md)
and [tasks.md](tasks.md). Its source is available in [Git history](https://github.com/s4njee/rssterm/tree/70a1b56/src-tauri).

## Features

- **Keyboard first.** Vim-style movement, with the common keys shown in the status bar.
- **Fast.** The G2 release-build benchmark measured 1.7 ms median navigation frames with
  10,000 articles. [Benchmark details](plan-gpui.md#8-milestones).
- **Native reader.** Formatted feed articles, HTTPS images, text selection, and collapsible Hacker News replies.
- **Subscriptions.** Feed discovery, folders, and OPML import and export.
- **Search.** Filter the current view by article title or feed name.
- **Full text.** Enable **Fetch full content** from a feed's context menu. Cached article pages
  open offline, and the feed's own text remains available when extraction fails or is turned off.
- **Flexible layout.** Resize the list, choose which panes to show, or use the single-column layout
  in windows under 900 pixels.
- **Appearance.** Choose a theme, background tint, interface scale, and a preset or custom accent.
- **macOS Dock badge.** Turn on the unread count in Settings.
- **RSS, Atom and JSON Feed**, normalised as they arrive.
- **Polite sync.** Every 15 minutes by default, with conditional requests so an unchanged feed
  costs one `304`, and backoff for feeds that keep failing.
- **Bounded storage.** Articles are pruned 90 days after you *read* them, never by publication
  date. Starred, saved and unread articles are always kept.
- **Sanitised in Rust.** Feed HTML is cleaned before it is stored.

## Screenshots

The screenshots show rssterm's demo library. Below 900 pixels, the feed rail stays accessible
while the list and reader take turns using the main pane.

<img src="docs/screenshots/gpui/themes/narrow.png" alt="Single-column reader with the feeds rail and a back button" width="520">

Appearance samples include [Dark](docs/screenshots/gpui/themes/dark.png),
[Light](docs/screenshots/gpui/themes/light.png),
[Blackbird](docs/screenshots/gpui/themes/blackbird.png),
[Blackbird light](docs/screenshots/gpui/themes/blackbird-light.png),
[macOS dark](docs/screenshots/gpui/themes/macos-dark.png),
[macOS light](docs/screenshots/gpui/themes/macos-light.png),
[High contrast](docs/screenshots/gpui/themes/high-contrast.png), and
[System](docs/screenshots/gpui/themes/system.png).

## Getting started

Preview downloads are published on [GitHub Releases](https://github.com/s4njee/rssterm/releases).
The Apple Silicon preview uses an ad-hoc signature and awaits Apple notarization. The Linux
x64 preview targets Ubuntu 24.04 and needs a graphical session with Vulkan.

To build from source, install [rustup](https://rustup.rs) and, on macOS, the Xcode command
line tools. Rustup installs the pinned Rust version.

```sh
git clone https://github.com/s4njee/rssterm.git
cd rssterm
cargo run --release -p rssterm
```

The first build compiles GPUI and takes several minutes. On first launch rssterm subscribes to
eight technology and programming feeds and syncs them.

Pass `--demo` to open a self-contained sample library in memory.

```sh
cargo run -p rssterm -- --demo
```

macOS and Linux are the GPUI targets. CI checks both platforms.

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
| <kbd>Enter</kbd> | open the selected article |
| <kbd>o</kbd> | open the original in your browser |
| <kbd>y</kbd> / <kbd>Y</kbd> | copy article link / text |
| <kbd>Space</kbd> / <kbd>Shift</kbd>+<kbd>Space</kbd> | page down / up in the reader |
| <kbd>s</kbd> | star |
| <kbd>d</kbd> | save for later |
| <kbd>m</kbd> | mark read / unread |
| <kbd>u</kbd> | show unread only |
| <kbd>M</kbd> | mark the current feed, folder, or view read |
| <kbd>⌘Z</kbd> or <kbd>Ctrl+Z</kbd> | undo the last mark-read operation while its status message is visible |
| <kbd>/</kbd> | search articles |
| <kbd>a</kbd> | find and add a feed |
| <kbd>,</kbd> | settings |
| <kbd>?</kbd> | keyboard shortcuts |
| <kbd>g</kbd> <kbd>f</kbd> | choose a feed, folder, or view |
| <kbd>F10</kbd> | open the app menu for OPML, article copying, and layout controls |
| <kbd>g</kbd> <kbd>m</kbd> or <kbd>Shift+F10</kbd> | open the current feed or folder menu |
| <kbd>Esc</kbd> | dismiss an overlay, clear search, or go back to the list in a narrow window |
| <kbd>r</kbd>, <kbd>⌘R</kbd> or <kbd>F5</kbd> | refresh all feeds |
| <kbd>⌘↑</kbd> | up to the folder |
| <kbd>⌘⇧S</kbd> | show / hide the sidebar |
| <kbd>⌘Q</kbd> | quit |

## Development

### Layout

```
crates/
  rss-core/        database, sync, OPML and settings
  rss-html/        converts feed HTML to native reader blocks
  rss-ui/          the GPUI views, model, keys and theme
  rssterm-gpui/    the rssterm binary and the headless screenshot and timing example
design/            mockups and the original design handoff
```

The dark theme and its widgets come from
[blackbird](https://github.com/s4njee/xcaliburv2) and [mkit](https://github.com/s4njee/mkit),
pinned by commit in [Cargo.toml](Cargo.toml).

### Checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

### macOS packages

```sh
cargo build --locked --release -p rssterm
scripts/bundle-macos.sh target/release/rssterm dist-macos
```

The [macOS release workflow](.github/workflows/release-macos.yml) signs the app with a Developer
ID Application certificate, submits it for notarization, and uploads a ZIP containing the stapled
app. Configure `APPLE_CERTIFICATE` (a base64-encoded PKCS#12 certificate),
`APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY_P8` (the private key
contents), `APPLE_API_KEY` (the key ID), and `APPLE_API_ISSUER` in GitHub's `macos-release`
environment. [Apple notarization documentation](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)

### Screenshots and frame times

On macOS, the headless example draws the real window offscreen. It writes to the database it is
given, so use a seeded folder or a copy, never your own.

```sh
cargo run -p rssterm --example headless -- demo-shot demo.png
cargo run -p rssterm --example headless -- demo-shot narrow.png 780
cargo run --release -p rssterm --example headless -- seed /tmp/rss10k 10000
cargo run --release -p rssterm --example headless -- shot /tmp/rss10k shot.png 4
cargo run --release -p rssterm --example headless -- perf /tmp/rss10k
```

### Design notes

- **Article identity.** Articles are keyed by the feed's own `<guid>` or `<id>`. Entries with
  neither are hashed from their content, so they don't look new on every sync. An edited article
  never comes back as unread or loses its star.
- **Unread counts** are SQL aggregates computed in one place, so the sidebar and the status bar
  can't disagree.
- **Retention counts from when you read an article**, so subscribing to a feed with a long
  backlog doesn't delete what you just read.
- **Sync and retention** are configurable in Settings, along with the native appearance and optional macOS badge.

## Licence

MIT
