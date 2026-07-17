# Handoff: RSS Reader — Terminal / Minimal Dark

## Overview
A keyboard-first RSS reader with a terminal aesthetic. Neutral dark theme, monospace throughout, single green accent. Covers a desktop three-pane layout (sidebar / article list / reader) and two mobile screens (feed list, article reader). Features shown: unread counts + read/unread state, star & save-for-later, folders/categories, search, and a clean reader view.

## About the Design Files
The files in this bundle are **design references created in HTML** — a prototype showing intended look and behavior, **not production code to copy directly**. The task is to **recreate these designs in the target codebase's existing environment** (React, Vue, SwiftUI, native, etc.), using its established components, patterns, and libraries. If no environment exists yet, choose the most appropriate framework for the project and implement there.

`RSS Reader.dc.html` is a "Design Component" that relies on `support.js` (a small runtime) purely so the prototype renders in-browser. **Ignore the DC/runtime mechanics** — they are not part of the design. Read the markup for structure, copy, and exact style values.

## Fidelity
**High-fidelity (hifi).** Final colors, typography, spacing, and states are specified. Recreate the UI faithfully using the codebase's existing libraries and patterns. This is a static hi-fi design (no live interactions wired), but all intended states are represented visually.

## Design Tokens

### Colors (neutral grays + single green accent)
| Token | Hex | Usage |
|---|---|---|
| bg-app | `#0a0b0a` | App background, status bar |
| bg-panel | `#0d0d0d` | Window/panel surfaces, phone body |
| accent | `#00e08a` | Green accent: unread dots, active feed, keybind highlights, links, star |
| accent-bg | `#12211a` | Selected-row / active-filter background (subtle green-tinted) |
| accent-bg-neutral | `#1a1a1a` | Secondary selected background (neutral) |
| border | `#232323` | All hairline borders / dividers |
| text-strong | `#f0f0f0` | Headings (h1) |
| text-primary | `#dcdcdc` | Titles, active labels |
| text-body | `#a8a8a8` | Body paragraph text |
| text-secondary | `#9a9a9a` | Base UI text, author name |
| text-muted | `#6a6a6a` | Meta, counts, secondary labels |
| text-faint | `#565656` | Timestamps, breadcrumbs |
| text-dim | `#3c3c3c` | Disabled/inactive glyphs, tree connectors |
| dot-read | `#333333` | Read-state hollow dot (`○`) outline color |

Selection highlight: `::selection { background:#00e08a; color:#0a0b0a }`.

### Typography
- **Font family (everything):** `'JetBrains Mono', monospace` (weights 400/500/700).
- Desktop reader h1: 30px / 700 / line-height 1.25 / letter-spacing -0.02em / `#f0f0f0`.
- Reader body: 15px / 400 / line-height 1.8 / `#a8a8a8`.
- Reader h2 (`## `-prefixed): 17px / 700 / `#dcdcdc`.
- Blockquote: 16px / line-height 1.6 / `#dcdcdc`, prefixed `> `, left border 2px `#00e08a`, padding-left 20px.
- List item title: 13px / line-height 1.4. List meta: 11.5px.
- Sidebar: 13px; section labels 11px, letter-spacing .1em, `#3c3c3c`.
- Status bar: 11.5px. Top bar: 12px.
- Mobile h1 (list): 22px/700; reader h1: 24px/700/lh1.28.

### Spacing / structure
- List rows: padding `10px 16px` (desktop), `14px 20px` (mobile); icon gap 10–11px.
- Sidebar rows: padding `5px 16px`; nested feed rows indented to `28px` left.
- Reader content: padding `40px 56px 80px`, max-width 720px (desktop); `24px 22px 50px` (mobile).
- No border radius on desktop panels (sharp/terminal). Phone bodies: border-radius 40px.
- Borders: 1px `#232323` everywhere. Active row: 2px left border `#00e08a`.
- Panel shadow: `0 40px 90px -30px rgba(0,0,0,.7)`.

## Screens / Views

### 1. Desktop — three-pane (1420 × 900)
Vertical stack: **top bar (38px)** → **body (flex, 3 columns)** → **status bar (30px)**.

**Top bar:** green `●` + `rssterm` wordmark, `·` separator, `55 unread`. Right-aligned: `[r]efresh`, `[a]dd feed`, `synced 4m ago`. Bracketed letters are keybind hints — the letter inside brackets is `#9a9a9a`, brackets/label `#6a6a6a`.

**Column A — Sidebar (250px, right border):**
- `FILTERS` label, then rows: **all** (active: bg `#12211a`, 2px left green border, count `55` in green), `★ starred` (8), `↓ read later` (3).
- `FEEDS` label, then collapsible folders (`▾ dev` / `▾ design` / `▾ industry`) each with a total count right-aligned. Nested feed rows show a `›` connector (green if the feed has unread, `#3c3c3c` if not), feed name (ellipsis-truncated), and unread count (green if >0, else `#6a6a6a`). `smashing mag` row shows the neutral selected background `#1a1a1a`.
- Feeds: dev = hacker news 12 / github blog 3 / lobsters 5; design = css-tricks 2 / smashing mag 2; industry = the verge 24 / ars technica 8 / stratechery 1.

**Column B — Article list (380px, right border):**
- Header (44px): green `$`, muted `grep`, `all --unread`, right `[/]` (search hint).
- Rows: leading dot (`●` green = unread, `○` `#333` = read), title (unread `#dcdcdc`, read `#6a6a6a`), meta line `feed · time` (unread `#565656`, read `#3c3c3c`).
- **Selected row** (the calm-interfaces article): bg `#12211a`, 2px left green border, title `#f0f0f0` with trailing `★`, meta `#9a9a9a`.
- Sample items in order: "Show HN: a local-first sync engine written in Rust" (hacker news · 18m), "The hidden cost of microservices at scale" (41m), **selected** "Designing calm interfaces — and why attention is the real currency ★" (smashing mag · 2h), "Container queries are finally everywhere" (css-tricks · 3h), "Apple's new chip pushes on-device AI further" (the verge · 4h), then read: "Introducing repository rulesets for everyone" (github blog · 5h), "Inside the race to standardize passkeys" (ars technica · 6h), "SQLite as an application file format, revisited" (lobsters · 8h), "The platform shift nobody is pricing in" (stratechery · 1d).

**Column C — Reader (flex fill):**
- Breadcrumb `smashing mag / design / calm-interfaces.md` (`#565656`).
- Green kicker `# DESIGN`.
- h1 title, byline row `@maya_ellison · 8 min · 2h ago`.
- Action chip row (12px, 1px `#232323` borders): `★ star` (green text), `✓ mark read`, `↓ save`, `↗ open` (rest `#9a9a9a`).
- Body: 2 paragraphs, an h2 `## Attention is a budget, not a well`, paragraph, blockquote, paragraph. (Full copy in the HTML.)

**Status bar (30px):** green `NORMAL` (vim mode), `3 of 55`, right-aligned keybind legend: `j/k move`, `o open`, `s star`, `m mark read`, `? help` (keys `#9a9a9a`, labels `#565656`).

### 2. Mobile — feed list (380 × 820, radius 40)
Status row (`9:41`) → header block (green `~/feeds/all` path + `55 unread`, bottom border) → scrollable list (same dot/title/meta pattern, 14–15px) → bottom nav (4 items: `≡ feed` active green, `★ star`, `▾ folders`, `/ search`, top border).

### 3. Mobile — reader (380 × 820)
Status row → nav bar (`‹ all` back, right actions `★ ✓ ↗`) → scrollable article (green `smashing mag / design` kicker, 24px h1, byline, body paragraphs + blockquote).

## Interactions & Behavior
Recreate these behaviors (design is static, but intent is:)
- **Select article** → loads it in the reader pane (desktop) / pushes reader screen (mobile). Selected row gets green-tinted bg + left border.
- **Mark read** → dot changes `●`→`○`, title/meta dim (unread `#dcdcdc`→`#6a6a6a`), feed & filter unread counts decrement.
- **Star** → toggles green `★`; appears in `starred` filter.
- **Save / read later** → adds to `read later` filter.
- **Keyboard (terminal-first, primary interaction model):** `j`/`k` next/prev article, `o` open in browser, `s` star, `m` mark read, `r` refresh, `a` add feed, `/` focus search, `?` help overlay. Status bar reflects a vim-style mode (`NORMAL`).
- **Folders** collapse/expand via the `▾` toggle.
- **Search** (`/`): filter list by query across titles/feeds.
- Transitions should be minimal/instant to match the terminal feel (avoid heavy easing/animation).

## State Management
- `articles[]`: { id, title, feed, folder, timestamp, isRead, isStarred, isSaved, body }.
- `feeds[]` / `folders[]`: name, unreadCount, collapsed.
- `activeFilter`: all | starred | read-later | feedId.
- `selectedArticleId`, `searchQuery`, `vimMode`.
- Unread counts derive from `articles` (per feed, per folder, global).
- Data fetching: poll/refresh feeds on `r` and on interval; show "synced Nm ago".

## Assets
No image assets — icons are Unicode/ASCII glyphs (`● ○ ★ ↓ ↗ ✓ › ▾ ≡ / $ #`). Reader hero image was removed in this direction. Font loaded from Google Fonts: JetBrains Mono. In the target codebase, swap glyphs for the app's existing icon set if preferred, keeping the monospace/terminal character.

## Files
- `RSS Reader.dc.html` — the full design (all screens). Read markup for exact structure, copy, and inline style values.
- `support.js` — prototype runtime only; **not part of the design**, do not port.
