<script lang="ts">
  /**
   * The handoff's two mobile screens, used when the window is too narrow for
   * three panes. Same store and components as the desktop layout — only the
   * chrome changes, so state survives a resize in either direction.
   */
  import ArticleBody from "./ArticleBody.svelte";
  import ArticleRow from "./ArticleRow.svelte";
  import Sidebar from "./Sidebar.svelte";
  import { readingTime, relativeTime } from "../time";
  import type { AppStore } from "../store.svelte";
  import type { Filter } from "../types";

  interface Props {
    store: AppStore;
  }

  let { store }: Props = $props();

  /** The `▾ folders` tab opens the sidebar as a sheet. */
  let foldersOpen = $state(false);

  let article = $derived(store.currentArticle);
  let bodyHtml = $derived(article?.contentHtml || article?.summary || "");

  const NAV: Array<{ glyph: string; label: string; filter?: Filter; action?: () => void }> = [
    { glyph: "≡", label: "feed", filter: { kind: "all" } },
    { glyph: "★", label: "star", filter: { kind: "starred" } },
    { glyph: "▾", label: "folders", action: () => (foldersOpen = true) },
    { glyph: "/", label: "search", action: () => store.focusSearch() },
  ];

  function navActive(item: (typeof NAV)[number]): boolean {
    if (item.label === "folders") return foldersOpen;
    if (!item.filter) return false;
    return store.activeFilter.kind === item.filter.kind;
  }
</script>

{#if store.narrowView === "reader" && article}
  <div class="screen">
    <nav class="reader-nav">
      <button class="back" onclick={() => (store.narrowView = "list")}>‹ {store.scope}</button>
      <div class="nav-actions">
        <button class:on={article.isStarred} onclick={() => store.toggleStar(article.id)}>★</button>
        <button class:on={article.isRead} onclick={() => store.toggleRead(article.id)}>✓</button>
        <button onclick={() => store.openCurrent()}>↗</button>
      </div>
    </nav>

    <!-- Keyed by article id so switching articles remounts the pane at the top,
         and tagged so `space` can page it (see keyboard.ts). -->
    {#key article.id}
      <div class="reader scroll" data-reader-scroll>
        <div class="kicker">
          {article.feedTitle}{article.folderName ? ` / ${article.folderName}` : ""}
        </div>
        <h1>{article.title}</h1>
        <div class="byline">
          {[
            article.author ? `@${article.author}` : null,
            readingTime(article.contentHtml),
            article.publishedAt ? `${relativeTime(article.publishedAt, store.nowMs)} ago` : null,
          ]
            .filter(Boolean)
            .join(" · ")}
        </div>

        {#if bodyHtml}
          <ArticleBody html={bodyHtml} onLinkClick={(url) => store.openUrl(url)} />
        {:else}
          <div class="empty">this feed provides no content — ↗ to open the original</div>
        {/if}
      </div>
    {/key}
  </div>
{:else}
  <div class="screen">
    <header class="list-header">
      <div class="path">~/feeds/{store.scope}</div>
      <div class="count">
        {store.summary.total} <span class="unread-label">unread</span>
      </div>
      {#if store.searchActive || store.searchQuery}
        <input
          class="search"
          type="text"
          value={store.searchQuery}
          placeholder="search"
          spellcheck="false"
          autocomplete="off"
          oninput={(e) => store.setSearch(e.currentTarget.value)}
          onfocus={() => store.focusSearch()}
          onblur={() => store.blurSearch()}
        />
      {/if}
    </header>

    <div class="rows scroll">
      {#each store.articles as item (item.id)}
        <ArticleRow
          article={item}
          selected={item.id === store.selectedId}
          nowMs={store.nowMs}
          onSelect={(id) => store.select(id)}
        />
      {/each}

      {#if store.articles.length === 0 && !store.loadingList}
        <div class="empty">{store.searchQuery ? "no matches" : "nothing here"}</div>
      {/if}
    </div>

    <nav class="bottom-nav">
      {#each NAV as item (item.label)}
        <button
          class:active={navActive(item)}
          onclick={() => (item.filter ? store.setFilter(item.filter) : item.action?.())}
        >
          <span class="glyph" aria-hidden="true">{item.glyph}</span>
          {item.label}
        </button>
      {/each}
    </nav>
  </div>
{/if}

{#if foldersOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="sheet" onclick={() => (foldersOpen = false)}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="sheet-panel" onclick={(e) => e.stopPropagation()}>
      <Sidebar
        folders={store.folders}
        feeds={store.feeds}
        summary={store.summary}
        activeFilter={store.activeFilter}
        onSelectFilter={(filter) => {
          store.setFilter(filter);
          foldersOpen = false;
        }}
        onToggleFolder={(id) => store.toggleFolder(id)}
      />
    </div>
  </div>
{/if}

<style>
  .screen {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
  }

  /* ---- list screen ---- */

  .list-header {
    padding: 12px 20px 14px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .path {
    color: var(--accent);
    font-size: var(--fs-ui);
    margin-bottom: 2px;
  }

  .count {
    font-size: 22px;
    font-weight: 700;
    color: var(--text-strong);
    letter-spacing: -0.01em;
  }

  .unread-label {
    color: var(--text-muted);
    font-weight: 400;
  }

  .search {
    width: 100%;
    margin-top: 10px;
    color: var(--text-primary);
    caret-color: var(--accent);
    border-bottom: 1px solid var(--border);
    padding-bottom: 4px;
    font-size: var(--fs-list);
  }

  .search::placeholder {
    color: var(--text-dim);
  }

  .rows {
    flex: 1;
    min-height: 0;
    font-size: 14px;
  }

  /* Mobile rows are roomier than the desktop's; ArticleRow's own padding is
     tuned for the three-pane list. */
  .rows :global(.row) {
    padding: 14px 20px 14px 22px;
    gap: 11px;
  }

  .rows :global(.row.selected) {
    padding-left: 20px;
  }

  .rows :global(.meta) {
    font-size: 12px;
  }

  .bottom-nav {
    display: flex;
    justify-content: space-between;
    padding: 12px 26px max(28px, env(safe-area-inset-bottom));
    border-top: 1px solid var(--border);
    font-size: var(--fs-label);
    flex-shrink: 0;
  }

  .bottom-nav button {
    color: var(--text-muted);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .bottom-nav button.active {
    color: var(--accent);
  }

  .glyph {
    font-size: 16px;
  }

  /* ---- reader screen ---- */

  .reader-nav {
    padding: 12px 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--border);
    font-size: var(--fs-list);
    flex-shrink: 0;
  }

  .back {
    color: var(--text-secondary);
  }

  .nav-actions {
    display: flex;
    gap: 18px;
  }

  .nav-actions button {
    color: var(--text-secondary);
  }

  .nav-actions button.on {
    color: var(--accent);
  }

  .reader {
    flex: 1;
    min-height: 0;
    padding: 24px 22px 50px;
  }

  .kicker {
    color: var(--accent);
    font-size: var(--fs-ui);
    margin-bottom: 12px;
  }

  h1 {
    margin: 0 0 14px;
    font-weight: 700;
    font-size: 24px;
    line-height: 1.28;
    letter-spacing: -0.01em;
    color: var(--text-strong);
    text-wrap: pretty;
  }

  .byline {
    font-size: var(--fs-ui);
    color: var(--text-muted);
    margin-bottom: 24px;
  }

  .empty {
    padding: 14px 20px;
    color: var(--text-dim);
    font-size: var(--fs-list);
  }

  /* ---- folders sheet ---- */

  .sheet {
    position: fixed;
    inset: 0;
    background: rgba(10, 11, 10, 0.8);
    z-index: 10;
  }

  .sheet-panel {
    height: 100%;
    width: min(320px, 86vw);
    background: var(--bg-panel);
    border-right: 1px solid var(--border);
    display: flex;
  }

  .sheet-panel :global(.sidebar) {
    width: 100%;
  }
</style>
