<script lang="ts">
  import { filterEquals } from "../filter";
  import type { Feed, Filter, Folder, UnreadSummary } from "../types";

  interface Props {
    folders: Folder[];
    feeds: Feed[];
    summary: UnreadSummary;
    activeFilter: Filter;
    onSelectFilter: (filter: Filter) => void;
    onToggleFolder: (id: number) => void;
  }

  let { folders, feeds, summary, activeFilter, onSelectFilter, onToggleFolder }: Props = $props();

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

  {#each folders as folder (folder.id)}
    {@const folderUnread = summary.perFolder[folder.id] ?? 0}
    <button class="folder-row" onclick={() => onToggleFolder(folder.id)}>
      <span class="chevron" aria-hidden="true">{folder.collapsed ? "▸" : "▾"}</span>
      <span class="name">{folder.name}</span>
      <span class="count">{folderUnread}</span>
    </button>

    {#if !folder.collapsed}
      {#each feedsIn(folder.id) as feed (feed.id)}
        {@const unread = summary.perFeed[feed.id] ?? 0}
        {@const selected = filterEquals(activeFilter, { kind: "feed", id: feed.id })}
        <button
          class="feed-row"
          class:selected
          class:has-unread={unread > 0}
          onclick={() => onSelectFilter({ kind: "feed", id: feed.id })}
          title={feed.lastError ?? feed.title}
        >
          <span class="connector" class:accent={unread > 0} aria-hidden="true">›</span>
          <span class="name">{feed.title}</span>
          {#if feed.lastError}
            <span class="error-glyph" title={feed.lastError}>!</span>
          {/if}
          <span class="count" class:accent={unread > 0}>{unread}</span>
        </button>
      {/each}
    {/if}
  {/each}

  {#each looseFeeds as feed (feed.id)}
    {@const unread = summary.perFeed[feed.id] ?? 0}
    {@const selected = filterEquals(activeFilter, { kind: "feed", id: feed.id })}
    <button
      class="feed-row"
      class:selected
      class:has-unread={unread > 0}
      onclick={() => onSelectFilter({ kind: "feed", id: feed.id })}
    >
      <span class="connector" class:accent={unread > 0} aria-hidden="true">›</span>
      <span class="name">{feed.title}</span>
      <span class="count" class:accent={unread > 0}>{unread}</span>
    </button>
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
