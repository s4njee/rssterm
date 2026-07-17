# rssterm — Backlog

Post-v1 work, in rough priority order. The governing rule, per the design's own
thesis: **calm and lightweight beats capable**. Every item below states why it
earns its place; anything that can't justify itself against that bar lives in
"Not doing" at the bottom.

Effort: **S** = under an hour, **M** = a session, **L** = multiple sessions.

---

## P1 — Bugs and loose ends from v1

These are defects or half-wired features, not new scope.

- **B1 (S) Per-feed refresh actually refreshes one feed.**
  The sidebar context menu's "refresh" calls `refresh_all` — the backend's
  `refresh_feed` command exists and is registered but nothing invokes it. Wire
  the menu item (and narrow-layout equivalent) to `refreshFeed(feed.id)`.

- **B2 (S) Reset reader scroll on article change.**
  Selecting a new article keeps the previous article's scroll offset. Scroll
  the reader pane to top when `currentArticle.id` changes.

- **B3 (S) Status bar `x of N` should be honest about N.**
  With a large feed it reads "0 of 200" when 2,524 articles match the filter,
  because N is the *loaded page*, not the result count. Either add a cheap
  `count_articles(filter, search)` query, or render `200+` when another page
  exists. Pick whichever reads better; do not add a running total to state.

- **B4 (S) `d` (save for later) is missing from the status bar legend.**
  It's in the help overlay but not the always-visible legend, making the
  read-later feature nearly undiscoverable. The handoff's legend shows five
  items; swap one in contextually or append it — visual check against the
  design before settling.

- **B5 (S) Escape in the add-feed modal while the URL field is focused.**
  Escape closes the modal via the global INSERT-mode branch, but only blurs
  the field on first press when focus is in an input — verify one press (not
  two) closes the modal, and fix if it's two.

## P2 — Small wins that finish existing features

Backend support already exists for most of these; they are UI affordances.

- **F1 (S) Mark all read.**
  `mark_filter_read` is implemented and tested in Rust with zero UI. Add
  `shift+M` (or `ctrl+m`) to mark the current filter read, with the count in a
  transient status message ("marked 24 read"). This is the single most-used
  operation in any reader; it's indefensible that the backend has it and the
  user doesn't.

- **F2 (S) Unread-only toggle.**
  The list header literally renders `--unread` as static text; make it true.
  `u` toggles the flag, header shows `--unread` / `--all`, filter composes
  with search. One boolean in the store, one `WHERE` clause already supported
  by the repo's filter shapes (add `unread` as a modifier, not a new filter).

- **F3 (S) Keyboard scrolling in the reader.**
  `space` / `shift+space` (or `ctrl+d/u`) page the reader pane. j/k own list
  navigation, so reading a long article currently requires the mouse — the one
  place the "keyboard-first" claim breaks down.

- **F4 (S) `gg` chord.**
  v1 shipped bare `g` for top to avoid a chord state machine. A two-key chord
  with a 500ms timeout is ~15 lines in the existing keyboard controller and
  makes `G`/`gg` behave the way vim hands expect. Keep bare `g` working too.

- **F5 (M) Article retention.**
  The database grows without bound (2,500 articles in one feed during testing
  was effortless to create). Prune on startup: delete read articles older than
  N days (default 90) that are neither starred nor saved. Starred/saved are
  permanent by definition. One `DELETE` + one setting; this *preserves*
  lightweightness rather than adding to it.

- **F6 (S) Backoff for dead feeds.**
  A feed that has failed its last K syncs gets skipped until a manual refresh
  or a longer interval passes. Prevents hammering dead URLs every 15 minutes
  forever. `consecutive_failures` column + a guard in the scheduler path.

## P3 — Features with a real case

- **F7 (M) Minimal settings, terminal-style.**
  Two or three knobs have appeared already (sync interval, retention days) and
  more will. Resist a settings *screen*; extend the existing `$ add` modal
  pattern instead — a `$ set` prompt (`set interval 30m`, `set retention 90d`,
  `set` alone lists current values). Storage is the existing `ui_state` table.
  Hard cap: if a knob wouldn't be used weekly, it doesn't get added.

- **F8 (L) Full-text extraction, per-feed and opt-in.**
  The deliberate v1 gap that hurts most in practice: summary-only feeds (HN
  links, many newsletters) make the reader pane a teaser. Add "fetch full
  content" as a per-feed toggle (context menu) using a readability-style
  extraction in Rust, run at sync time, stored in a separate column so the
  original is never destroyed, sanitized by the existing ammonia pass.
  Opt-in per feed keeps sync fast and respects sites that don't want it.
  This is the one L-sized item that clearly earns its complexity.

- **F9 (S) Dock badge with unread count (macOS).**
  Calmer than notifications, already the platform idiom, and one
  `set_badge_count` call on the existing `unread_summary` reload path. Off by
  default if F7 lands; otherwise always-on is fine — the design's whole point
  is that the unread count is the one signal that matters.

- **F10 (M) Signed, notarized release build.**
  Currently the bundle is unsigned, so distribution means right-click-open
  instructions. Signing + notarization in CI (needs an Apple Developer cert as
  a repo secret). Explicitly *not* auto-update — `tauri-plugin-updater` plus
  an update server is real complexity; a GitHub Releases page is not.

## P4 — Only if a real need shows up

Parked, with the trigger that would promote them.

- **FTS5 search.** LIKE over title+feed is instant at current scale and the
  design only promises title/feed search. Promote if body search is ever
  wanted *and* LIKE over content proves too slow — not before.
- **Feed/folder manual ordering.** `sort_order` columns already exist; today
  everything sorts alphabetically and nobody has missed it. Promote on the
  first genuine "I want X above Y".
- **Starred/saved sections in narrow layout's bottom nav.** The `★ star` tab
  covers starred; saved is reachable only via folders overlay → read later.
  Promote if narrow layout gets real use.
- **Keyboard-driven feed management** (`dd` to unsubscribe, rename in place).
  The context menu works; chords here are cuteness until someone manages
  dozens of feeds.

## Not doing

Each of these was considered and rejected *because* of the lightweight rule,
not overlooked. Revisit only if the app's mission changes.

- **Cloud sync / accounts / Feedbin-Miniflux-etc. backends.** This is a
  local-first reader. Sync services double the state model (local vs remote
  truth) and drag in auth, conflicts, and API churn. OPML export is the
  portability story.
- **Notifications.** The design's thesis is that attention is a budget; a
  reader that interrupts you has failed. The dock badge (F9) is the ceiling.
- **Theming / user-configurable colors.** The palette *is* the product. One
  accent, two surfaces, a text ramp — a theme system would exist to break it.
- **Tagging, scoring, AI summaries, read-time analytics.** All of them turn a
  reader into a dashboard. Star and save-for-later are the entire
  organizational surface, deliberately.
- **Native mobile (Tauri iOS/Android).** The narrow layout already implements
  the mobile design for small windows. Native mobile means app stores,
  signing, touch QA — a second product. Would need its own justification, not
  a backlog line.
- **Plugin system / extensibility hooks.** The failure mode of every reader
  that came before. The codebase is small enough to just edit.
- **Auto-update.** See F10 — a Releases page suffices at this scale.
- **Animations/transitions.** Locked out globally in `app.css` by design.

---

## Suggested next session

P1 in one sitting (five S items, all verifiable in the running app), then F1 +
F2 + F3 — after which every feature the backend implements has a surface, the
design's `--unread` copy is true, and keyboard-first holds end to end. F5/F6
next to keep long-running installs healthy. Everything after that on demand.
