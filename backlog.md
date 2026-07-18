# rssterm — Backlog

Post-v1 work, in rough priority order. The governing rule, per the design's own
thesis: **calm and lightweight beats capable**. Every item below states why it
earns its place; anything that can't justify itself against that bar lives in
"Not doing" at the bottom.

Effort: **S** = under an hour, **M** = a session, **L** = multiple sessions.

---

## ✅ P1 — Bugs and loose ends from v1 — **done**

These were defects or half-wired features, not new scope.

- **B1 (S) Per-feed refresh actually refreshes one feed.** ✅
  The context menu's "refresh" called `refresh_all`, so refreshing one feed hit
  all eleven. Now calls `refresh_feed`, which also bypasses backoff — a manual
  refresh is the user overriding us. *Verified: refreshing Rust Blog moved only
  its `last_attempt_at`; the other feeds' were untouched.*

- **B2 (S) Reset reader scroll on article change.** ✅
  *Fixing this introduced a second bug worth knowing about: the obvious effect
  (`void article?.id`) re-runs on **any** change to `article`, because reading a
  field makes the whole object a dependency — so starring an article scrolled
  the reader back to the top mid-read. Now guarded on the id actually changing.*

- **B3 (S) Status bar `x of N` honest about N.** ✅
  Added `count_articles`, sharing one `list_where` builder with `list_articles`
  so the count can never disagree with the rows. *Verified: hacker news reads
  "0 of 10" under `--unread` and "0 of 12" under `--all`.*

- **B4 (S) `d` missing from the status bar legend.** ✅
  Appended, making six. Save-for-later had a sidebar filter with no visible way
  to put anything in it.

- **B5 (S) Escape in the add-feed modal.** ✅
  Was already one press. Verified rather than assumed, with focus in the field.

## ✅ P2 — Small wins that finish existing features — **done**

- **F1 (S) Mark all read.** ✅ `M`, scoped to the active filter, reporting
  "marked 10 read". *Verified: cleared hacker news (10) and left the other
  feeds alone.*

- **F2 (S) Unread-only toggle.** ✅ `u`, or click the flag. The header's
  `--unread` was static text; it now shows `--unread`/`--all` for real and
  composes with filters and search. Persisted across restarts.
  *One thing the plan missed:* opening an article marks it read, so under
  `--unread` the row you are reading would vanish from under you on the next
  reload — taking the reader pane and your place in the list. The query pins
  the selected article (`keep_id`) until you move on.

- **F3 (S) Keyboard scrolling in the reader.** ✅ `space` / `shift+space`.

- **F4 (S) `gg` chord.** ✅ **Resolved by deleting the ticket, not by code.**
  Bare `g` already goes to the top, so `gg` goes to the top twice — idempotent.
  Vim muscle memory already works; a chord state machine would have bought no
  behaviour, only the ability to reject a lone `g`. The help now reads `gg / G`.

- **F5 (M) Article retention.** ✅ Read articles older than 90 days are pruned
  at launch. Starred, saved and **unread** articles are exempt — deleting
  something the user has not seen is the one unforgivable bug for a reader.
  *Deviation:* no setting. A fixed 90 days is one constant; a knob with no UI
  would repeat exactly the mistake F1 existed to fix. F7 can expose it if
  anyone wants a different number.

- **F6 (S) Backoff for dead feeds.** ✅ Three failures are free (blips happen),
  then the wait doubles 1h → 16h. Scheduled runs respect it; pressing `r` or
  refreshing one feed ignores it.

## P1b — Found during the documentation pass

Writing a header for every function meant reading every function, which turned
up more than it fixed. Three were fixed in that pass because they were pure
cleanup; the rest are recorded here because they change behaviour and deserve a
decision rather than a drive-by edit.

**Fixed already:** the `toggle*` methods fell back to `currentArticle` without
checking its id, so a toggle on an article outside the loaded page derived the
new value from whatever was open in the reader; `reloadCounts` was the one
loader that could reject, and three event listeners `void` it, so a failed
sidebar read was an unhandled rejection the user never saw; a nested `if
(reset)` inside `loadArticles` made an outer condition dead on the paging path.

- **B6 (M) `prune_articles` keys off publication time, not read time.**
  `coalesce(published_at, created_at) < cutoff` means an article *published* two
  years ago but fetched and read today is eligible for deletion at the very next
  launch — the user reads it, relaunches, and it is gone. The mirror case is as
  bad: feeds that ship a far-future `published_at` (not rare) are never pruned
  at all. Retention should key off when the article was *read*, which needs a
  `read_at` column and a migration. This is the most consequential item on this
  list — it is silent, and it deletes.

- **B7 (S) `M` marks more read than the user can see.**
  `markAllRead` passes only the active filter, ignoring the search text and the
  `--unread` flag — but `list_where` is otherwise the single source of truth for
  "the current list". Search for `rust`, see three articles, press `M`, and the
  whole feed is marked read while the toast says a number that does not match
  anything on screen. Either pass the full `ListQuery`, or say "mark feed read"
  and stop implying the visible list. Destructive, so it needs a decision.

- **B8 (S) `rename_folder` can create duplicate folder names.**
  `create_folder` deliberately reuses an existing folder case-insensitively;
  `rename_folder` has no such check, so `Tech` can be renamed to `news` beside an
  existing `News`. `find_folder_by_name` then returns whichever row SQLite picks,
  and a later OPML import files feeds into the wrong one.

- **B9 (S) `find_feed_by_url` is exact-match.**
  Its folder counterpart uses `COLLATE NOCASE`, but feed URLs differing only by
  trailing slash, scheme or case count as different feeds — so the
  `DuplicateFeed` guard misses the most common way a user re-adds a feed they
  already have.

- **B10 (S) Missing-row handling is inconsistent.**
  `toggle_star`/`toggle_saved`, `get_feed` and `get_article` return `NotFound`
  for an unknown id; `set_folder_collapsed`, `rename_folder`, `delete_folder`,
  `rename_feed`, `move_feed` and `remove_feed` all silently report success.
  Callers cannot tell "renamed" from "that feed is gone".

- **B11 (S) `restoreUiState` loses every preference if one read fails.**
  The three `getUiState` calls share a `Promise.all`, so one rejection sends
  filter, selection *and* `unreadOnly` back to defaults.

- **B12 (S) `lastSyncedAt` only ever moves forward.**
  Removing the last feed leaves the top bar reporting a sync time for feeds that
  no longer exist.

- **B13 (XS) Cross-boundary naming drift.**
  The TS interface is `SyncError`, the Rust struct is `SyncErrorEvent` — a grep
  across the boundary misses it. And `types.ts` says it mirrors `models.rs`, but
  `SettingsSaved` actually lives in `commands.rs`.

## P3 — Features with a real case

- **F7 (M) Minimal settings, terminal-style.** ✅ **done**
  A `$ set` prompt on `,` (and the app menu's ⌘,), in the same shape as `$ add`.
  Exactly two settings — sync interval and retention — both of which were
  hardcoded constants the user could not see. Values are picked from a fixed
  list, not typed: with two settings and a handful of sensible answers, a list
  is less code than a parser *and* less to learn than a syntax.

  *The stated cap here was wrong and has been replaced.* "If a knob wouldn't be
  used weekly, it doesn't get added" would have killed both of these — nobody
  changes retention weekly — and settings are set-once by nature. The real bar,
  now recorded in `settings.rs`: **the default must fail enough people to be
  worth a permanent knob, a line of UI and a migration path, forever.** Both
  qualify: 15-minute polling is wrong on a metered connection, and a 90-day
  retention *deletes the user's articles*.

  Two things the plan did not anticipate:
  - Retention had to apply on save, not at next launch. A setting that appears
    to do nothing until you restart is a setting people set twice.
  - Because saving can delete articles, the prompt warns before a shrink and
    the result reports the count ("pruned 5 old articles") rather than doing it
    quietly.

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

P1, P2 and F7 are done: every feature the backend implements has a surface, the
design's `--unread` copy is true, keyboard-first holds end to end, storage is
bounded, and the two constants that silently governed the app are now visible
and changeable.

**Start with B6 and B7.** Both are silent and both destroy data the user did not
ask to lose, which puts them ahead of any feature. B8–B13 are a tidy afternoon
after that.

**F8 (full-text extraction)** is the next feature, on demand — the one users
will actually feel, and the only remaining item whose complexity is clearly
earned. F9 (dock badge) and F10 (signing) are both small and independent.

Before adding a third setting, re-read the bar in `settings.rs`. The pressure
to add "just one more" is exactly what the Not-doing list exists to resist.
