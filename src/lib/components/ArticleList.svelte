<script lang="ts">
  /**
   * The middle pane: the `$ grep` header, the rows, and the search box.
   *
   * Paging is driven from the scroll position rather than a button — the
   * handler asks for more once the remaining scroll falls under one viewport,
   * so a long feed fills in before the user reaches the end.
   */
  import ArticleRow from "./ArticleRow.svelte";
  import type { ArticleListItem } from "../types";

  interface Props {
    articles: ArticleListItem[];
    /** Label of the active filter, e.g. `all` or `smashing mag`. */
    scope: string;
    selectedId: number | null;
    searchQuery: string;
    /** True while the search input owns the keyboard (INSERT mode). */
    searchActive: boolean;
    /** Whether read articles are hidden — the header's `--unread` flag. */
    unreadOnly: boolean;
    loading: boolean;
    nowMs: number;
    onSelect: (id: number) => void;
    onSearchInput: (query: string) => void;
    onSearchFocus: () => void;
    onSearchBlur: () => void;
    onToggleUnreadOnly: () => void;
    /** Called near the end of the list to page in more rows. */
    onLoadMore: () => void;
  }

  let {
    articles,
    scope,
    selectedId,
    searchQuery,
    searchActive,
    unreadOnly,
    loading,
    nowMs,
    onSelect,
    onSearchInput,
    onSearchFocus,
    onSearchBlur,
    onToggleUnreadOnly,
    onLoadMore,
  }: Props = $props();

  let listEl: HTMLDivElement | undefined = $state();
  let searchEl: HTMLInputElement | undefined = $state();

  /**
   * Focus follows the store's search state so `/` can drive it from anywhere.
   *
   * The focus is deferred a task: `/` opens search from a keydown handler, and
   * focusing the input while that keystroke is still being dispatched lets the
   * "/" itself land in the box as text — preventDefault on the keydown does not
   * stop it once focus has moved. Waiting until the keystroke is fully consumed
   * gives an empty box.
   */
  $effect(() => {
    if (searchActive) {
      const timer = setTimeout(() => searchEl?.focus(), 0);
      return () => clearTimeout(timer);
    }
    if (document.activeElement === searchEl) searchEl?.blur();
  });

  /**
   * Keep the keyboard-selected row visible. `block: "nearest"` scrolls only
   * when the row is actually out of view, which matches how j/k feels in vim.
   */
  $effect(() => {
    if (selectedId === null || !listEl) return;
    const row = listEl.querySelector(`[data-article-id="${selectedId}"]`);
    row?.scrollIntoView({ block: "nearest" });
  });

  function handleScroll() {
    if (!listEl || loading) return;
    const remaining = listEl.scrollHeight - listEl.scrollTop - listEl.clientHeight;
    if (remaining < listEl.clientHeight) onLoadMore();
  }
</script>

<section class="list-pane">
  <div class="header">
    <span class="prompt" aria-hidden="true">$</span>
    <span class="cmd">grep</span>
    {#if searchActive || searchQuery}
      <input
        bind:this={searchEl}
        class="search"
        type="text"
        value={searchQuery}
        placeholder="{scope} --search"
        spellcheck="false"
        autocomplete="off"
        oninput={(e) => onSearchInput(e.currentTarget.value)}
        onfocus={onSearchFocus}
        onblur={onSearchBlur}
      />
    {:else}
      <span class="scope">{scope}</span>
      <!-- The design renders `--unread` as static text; it is a real flag, so
           it reads as a flag: accent when on, and clickable either way. -->
      <button
        class="flag"
        class:on={unreadOnly}
        onclick={onToggleUnreadOnly}
        title="u — show unread only"
      >
        {unreadOnly ? "--unread" : "--all"}
      </button>
      <span class="search-hint" aria-hidden="true">[/]</span>
    {/if}
  </div>

  <div class="rows scroll" bind:this={listEl} onscroll={handleScroll}>
    {#each articles as article (article.id)}
      <ArticleRow {article} selected={article.id === selectedId} {nowMs} {onSelect} />
    {/each}

    {#if articles.length === 0 && !loading}
      <div class="empty">
        {searchQuery ? "no matches" : "nothing here"}
      </div>
    {/if}

    {#if loading}
      <div class="empty">loading…</div>
    {/if}
  </div>
</section>

<style>
  .list-pane {
    width: var(--list-w);
    flex-shrink: 0;
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .header {
    height: var(--list-header-h);
    flex-shrink: 0;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    padding: 0 16px;
    gap: 8px;
    font-size: var(--fs-ui);
  }

  .prompt {
    color: var(--accent);
  }

  .cmd {
    color: var(--text-muted);
  }

  .scope {
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .flag {
    color: var(--text-dim);
    flex: 1;
    white-space: nowrap;
  }

  .flag.on {
    color: var(--accent);
  }

  .flag:hover {
    color: var(--text-primary);
  }

  .search {
    flex: 1;
    color: var(--text-secondary);
    min-width: 0;
    caret-color: var(--accent);
  }

  .search::placeholder {
    color: var(--text-dim);
  }

  .search-hint {
    color: var(--text-dim);
  }

  .rows {
    flex: 1;
    font-size: var(--fs-list);
    min-height: 0;
  }

  .empty {
    padding: 10px 16px;
    color: var(--text-dim);
    font-size: var(--fs-list);
  }
</style>
