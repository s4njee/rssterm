<script lang="ts">
  /**
   * Filters, then the folder and feed tree.
   *
   * Counts are read straight off each `Feed`/`Folder` rather than a separate
   * map, so a row and its badge cannot disagree. `summary` supplies only the
   * three built-in filter totals.
   *
   * Also the entry point for feed management: right-clicking a row raises the
   * context menu the parent owns.
   */
  import { filterEquals } from "../filter";
  import type { Feed, Filter, Folder, UnreadSummary } from "../types";

  interface Props {
    folders: Folder[];
    feeds: Feed[];
    /** Totals for the filter rows. Per-feed/folder counts live on the rows. */
    summary: UnreadSummary;
    activeFilter: Filter;
    onSelectFilter: (filter: Filter) => void;
    onToggleFolder: (id: number) => void;
    /** Right-click on a feed row (E8.2). Optional so the mobile sheet can omit it. */
    onFeedMenu?: (feed: Feed, x: number, y: number) => void;
    onFolderMenu?: (folder: Folder, x: number, y: number) => void;
  }

  let {
    folders,
    feeds,
    summary,
    activeFilter,
    onSelectFilter,
    onToggleFolder,
    onFeedMenu = () => {},
    onFolderMenu = () => {},
  }: Props = $props();

  const feedsIn = (folderId: number) => feeds.filter((f) => f.folderId === folderId);
  /** Feeds the user never filed into a folder; rendered after the folders. */
  let looseFeeds = $derived(feeds.filter((f) => f.folderId === null));
</script>

<aside class="sidebar scroll">
  <div class="section-label">FILTERS</div>

  {#each [{ filter: { kind: "all" } as Filter, label: "all", count: summary.total }, { filter: { kind: "starred" } as Filter, label: "★ starred", count: summary.starred }, { filter: { kind: "saved" } as Filter, label: "↓ read later", count: summary.saved }] as row (row.label)}
    {@const active = filterEquals(activeFilter, row.filter)}
    <button class="filter-row" class:active onclick={() => onSelectFilter(row.filter)}>
      <span class="name">{row.label}</span>
      <span class="count" class:accent={active}>{row.count}</span>
    </button>
  {/each}

  <div class="section-label feeds-label">FEEDS</div>

  {#snippet feedRow(feed: Feed)}
    {@const selected = filterEquals(activeFilter, { kind: "feed", id: feed.id })}
    <button
      class="feed-row"
      class:selected
      class:has-unread={feed.unreadCount > 0}
      onclick={() => onSelectFilter({ kind: "feed", id: feed.id })}
      title={feed.lastError ? `${feed.title} — ${feed.lastError}` : feed.title}
      oncontextmenu={(event) => {
        event.preventDefault();
        onFeedMenu(feed, event.clientX, event.clientY);
      }}
    >
      <span class="connector" class:accent={feed.unreadCount > 0} aria-hidden="true">›</span>
      <span class="name">{feed.title}</span>
      {#if feed.lastError}
        <span class="error-glyph" aria-label="sync failed">!</span>
      {/if}
      <span class="count" class:accent={feed.unreadCount > 0}>{feed.unreadCount}</span>
    </button>
  {/snippet}

  {#each folders as folder (folder.id)}
    <button
      class="folder-row"
      onclick={() => onToggleFolder(folder.id)}
      oncontextmenu={(event) => {
        event.preventDefault();
        onFolderMenu(folder, event.clientX, event.clientY);
      }}
    >
      <span class="chevron" aria-hidden="true">{folder.collapsed ? "▸" : "▾"}</span>
      <span class="name">{folder.name}</span>
      <span class="count">{folder.unreadCount}</span>
    </button>

    {#if !folder.collapsed}
      {#each feedsIn(folder.id) as feed (feed.id)}
        {@render feedRow(feed)}
      {/each}
    {/if}
  {/each}

  {#each looseFeeds as feed (feed.id)}
    {@render feedRow(feed)}
  {/each}

  {#if feeds.length === 0}
    <div class="empty">no feeds yet — [a]dd your first</div>
  {/if}
</aside>

<style>
  .sidebar {
    width: var(--sidebar-w);
    flex-shrink: 0;
    border-right: 1px solid var(--border);
    padding: 16px 0;
    font-size: var(--fs-list);
  }

  .section-label {
    padding: 0 16px 8px;
    color: var(--text-dim);
    font-size: var(--fs-label);
    letter-spacing: 0.1em;
  }

  .feeds-label {
    padding-top: 18px;
  }

  .filter-row,
  .folder-row,
  .feed-row {
    display: flex;
    align-items: center;
    width: 100%;
    gap: 0;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--text-muted);
    padding-left: 8px;
  }

  .count.accent {
    color: var(--accent);
  }

  /* Filters -------------------------------------------------- */
  /* Inactive rows carry the active row's 2px border as padding so the label
     baseline never shifts when selection moves. */
  .filter-row {
    padding: 5px 16px 5px 18px;
    color: var(--text-secondary);
  }

  .filter-row.active {
    padding-left: 16px;
    background: var(--accent-bg);
    border-left: 2px solid var(--accent);
    color: var(--text-primary);
  }

  .filter-row:hover:not(.active),
  .folder-row:hover,
  .feed-row:hover:not(.selected) {
    background: var(--accent-bg-neutral);
  }

  /* Folders -------------------------------------------------- */
  .folder-row {
    padding: 4px 16px;
    color: var(--text-muted);
    margin-top: 8px;
  }

  .chevron {
    width: 12px;
    flex-shrink: 0;
  }

  /* Feeds ---------------------------------------------------- */
  .feed-row {
    padding: 4px 16px 4px 28px;
    color: var(--text-secondary);
  }

  .feed-row.has-unread {
    color: var(--text-body);
  }

  .feed-row.selected {
    background: var(--accent-bg-neutral);
  }

  .connector {
    color: var(--text-dim);
    margin-right: 8px;
    flex-shrink: 0;
  }

  .connector.accent {
    color: var(--accent);
  }

  .error-glyph {
    color: var(--error);
    padding-left: 6px;
  }

  .empty {
    padding: 4px 16px;
    color: var(--text-dim);
    line-height: 1.5;
  }
</style>
