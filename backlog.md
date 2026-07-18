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

## P1b — Found during the documentation pass — **all done**

Writing a header for every function meant reading every function, which turned
up more than it fixed. Three were fixed in that pass because they were pure
cleanup; the rest were recorded here because they changed behaviour and deserved
a decision rather than a drive-by edit. B14 was then found while verifying B8,
and is the worst of the lot.

**Fixed already:** the `toggle*` methods fell back to `currentArticle` without
checking its id, so a toggle on an article outside the loaded page derived the
new value from whatever was open in the reader; `reloadCounts` was the one
loader that could reject, and three event listeners `void` it, so a failed
sidebar read was an unhandled rejection the user never saw; a nested `if
(reset)` inside `loadArticles` made an outer condition dead on the paging path.

- **B6 (M) `prune_articles` keyed off publication time, not read time.** ✅ **done**
  `coalesce(published_at, created_at) < cutoff` meant an article *published* two
  years ago but fetched and read today was eligible for deletion at the very next
  launch — read it, relaunch, gone. The mirror case was as bad: feeds shipping a
  far-future `published_at` were never pruned at all.

  Schema v3 adds `read_at`, stamped by `set_read` and `mark_filter_read` and
  cleared when an article is marked unread, so un-reading genuinely restarts the
  window. Retention now measures from it and ignores `published_at` entirely. A
  read row with no stamp is left alone rather than guessed at — failing to prune
  is a far smaller sin than deleting wrongly.

  Existing databases backfill `read_at = created_at`: we cannot know when old
  rows were read, but we know they were not read before they were fetched, and
  `created_at` is always later than `published_at` — so nothing becomes eligible
  sooner than it already was.

- **B7 (S) `M` marked more read than the user could see.** ✅ **done**
  Resolved by naming, not by changing behaviour: `M` still acts on the whole
  scope and still ignores the search text, but it is now called **mark feed
  read** instead of "mark everything in the list read", and the confirmation
  names what it cleared — `marked 2 read in github blog` rather than a bare
  count that matched nothing on screen. The store method is `markScopeRead`,
  since the scope may be a folder or filter as well as a feed.

- **B8 (S) `rename_folder` could create duplicate folder names.** ✅ **done**
  It now refuses a name another folder holds, matched the same case-insensitive
  way `create_folder` matches, while still allowing a folder to be recased onto
  itself. Without it the two disagreed: `create_folder` merges `News` into
  `news`, but a rename could sit a second one beside it, after which
  `find_folder_by_name` returned whichever row SQLite picked.

- **B9 (S) `find_feed_by_url` was exact-match.** ✅ **done**
  Matching now goes through a `feed_url_key` that folds only the differences
  that are never meaningful — case in scheme and host, a trailing slash, the
  fragment. Query strings are kept (plenty of feeds live at `?format=rss`), and
  `http`/`https` and `www.` are deliberately *not* folded, since those can be
  different servers and a redirect to the canonical URL is followed anyway.

  Also moved the duplicate check in `add_feed` to *before* the fetch. It ran
  after, so pasting a URL variant the server rejects surfaced as a confusing
  `404` rather than "already subscribed". It now checks what was typed first,
  and again once resolved, since a site URL can still land on a known feed.

- **B10 (S) Missing-row handling was inconsistent.** ✅ **done**
  Resolved by writing the rule down in the `repo` module header rather than
  flattening everything to one behaviour, because the split is defensible:
  **reads and edits report `NotFound`** (the user asked for a change and it did
  not happen, so claiming success leaves the UI reverting with no explanation),
  while **deletes and UI-state writes stay silent** (both idempotent — a feed
  already gone is the state the caller wanted). `rename_feed`, `move_feed` and
  `rename_folder` moved to the first group via an `update_one` helper.

- **B11 (S) `restoreUiState` lost every preference if one read failed.** ✅ **done**
  Each preference is now restored independently, and the filter's `JSON.parse`
  has its own guard, so a corrupt filter no longer takes the selection and
  `--unread` down with it.

- **B12 (S) `lastSyncedAt` only ever moved forward.** ✅ **done**
  Now assigned unconditionally, including null, so unsubscribing from the last
  feed stops the top bar reporting a sync that nothing remembers.

- **B13 (XS) Cross-boundary naming drift.** ✅ **done**
  TS `SyncError` renamed to `SyncErrorEvent` to match Rust, and the `types.ts`
  header now says which file each type actually comes from — `models.rs` for
  most, `settings.rs` for `Settings`, `commands.rs` for `SettingsSaved`.

- **B14 (M) The native dialogs did not work, and failed dangerously.** ✅ **done**
  Found while trying to verify B8, and much worse than the item that led to it.
  This webview implements neither `window.prompt` nor `window.confirm`, and they
  fail in opposite directions: `prompt` returns null, so **both rename actions
  silently did nothing**; `confirm` returns **true**, so **"unsubscribe" and
  "delete folder" destroyed data with no confirmation at all** — the guard on
  the one irreversible action in the app did not exist. Verified the hard way: a
  feed was deleted outright by a single menu click during testing.

  Replaced with an in-app `PromptModal` in the same `$ command` shape as `$ add`
  and `$ set`, covering both the text-input and confirm-only cases, spelling out
  the consequence before anything irreversible, and registering as a modal in
  the store so the key map stops treating letters as commands behind it.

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

**P1b is clear.** The two that silently lost data (B6, B7) and the eight that
followed are all fixed and verified in the running app.

One lesson worth keeping: every one of those was found by *reading* or *driving*
the code, not by the test suite, which was green throughout. B14 in particular —
a confirmation dialog that never appeared while its action went ahead anyway —
could only have been caught by clicking the button.

**F8 (full-text extraction)** is the next feature, on demand — the one users
will actually feel, and the only remaining item whose complexity is clearly
earned. F9 (dock badge) and F10 (signing) are both small and independent.

Before adding a third setting, re-read the bar in `settings.rs`. The pressure
to add "just one more" is exactly what the Not-doing list exists to resist.
