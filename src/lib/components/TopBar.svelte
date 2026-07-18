<script lang="ts">
  /**
   * The top bar: wordmark, unread total, the two key hints, and sync status.
   *
   * `nowMs` is passed in rather than read here so every relative timestamp in
   * the app re-renders on one shared tick instead of each component keeping
   * its own timer.
   */
  import { syncedLabel } from "../time";
  import KeyHint from "./KeyHint.svelte";

  interface Props {
    unread: number;
    syncing: boolean;
    /** Unix seconds of the last completed sync. */
    lastSyncedAt: number | null;
    /** Ticks so the relative label re-renders without a sync happening. */
    nowMs: number;
    onRefresh: () => void;
    onAddFeed: () => void;
  }

  let { unread, syncing, lastSyncedAt, nowMs, onRefresh, onAddFeed }: Props = $props();
</script>

<header class="topbar">
  <span class="dot" class:syncing aria-hidden="true">●</span>
  <span class="wordmark">rssterm</span>
  <span class="sep" aria-hidden="true">·</span>
  <span class="unread">{unread} unread</span>

  <div class="spacer"></div>

  <KeyHint key="r" label="efresh" onclick={onRefresh} />
  <KeyHint key="a" label="dd feed" onclick={onAddFeed} />
  <span class="synced">{syncing ? "syncing…" : syncedLabel(lastSyncedAt, nowMs)}</span>
</header>

<style>
  .topbar {
    height: var(--topbar-h);
    flex-shrink: 0;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    padding: 0 16px;
    gap: 16px;
    font-size: var(--fs-ui);
  }

  .dot {
    color: var(--accent);
  }

  /* No pulse — the terminal aesthetic rules out animation, so an active sync
     reads as a dimmed dot plus the "syncing…" label. */
  .dot.syncing {
    color: var(--text-muted);
  }

  .wordmark {
    color: var(--text-primary);
    font-weight: 500;
  }

  .sep {
    color: var(--text-dim);
  }

  .unread,
  .synced {
    color: var(--text-muted);
  }

  .spacer {
    flex: 1;
  }
</style>
