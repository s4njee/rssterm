<script lang="ts">
  import ArticleList from "./lib/components/ArticleList.svelte";
  import Reader from "./lib/components/Reader.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import StatusBar, { type VimMode } from "./lib/components/StatusBar.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import * as fixture from "./lib/fixture";
  import { filterLabel } from "./lib/filter";
  import type { Filter } from "./lib/types";

  // NOTE: shell scaffolding (tasks.md E1.3) — state is local and fed by the
  // design fixture. E4/E5 replace this with the stores + Tauri API.
  let folders = $state(fixture.folders);
  let feeds = $state(fixture.feeds);
  let articles = $state(fixture.articles);
  let summary = $state(fixture.unreadSummary);
  let activeFilter = $state<Filter>({ kind: "all" });
  let selectedId = $state<number | null>(fixture.calmInterfaces.id);
  let searchQuery = $state("");
  let searchActive = $state(false);
  let mode = $state<VimMode>("NORMAL");

  /** Drives every relative timestamp; ticking it re-renders "18m" -> "19m". */
  let nowMs = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (nowMs = Date.now()), 30_000);
    return () => clearInterval(id);
  });

  let scope = $derived(filterLabel(activeFilter, feeds, folders));
  let position = $derived(
    selectedId === null ? 0 : articles.findIndex((a) => a.id === selectedId) + 1,
  );
  let currentArticle = $derived(
    selectedId === fixture.calmInterfaces.id ? fixture.calmInterfaces : null,
  );

  function toggleFolder(id: number) {
    folders = folders.map((f) => (f.id === id ? { ...f, collapsed: !f.collapsed } : f));
  }
</script>

<div class="app">
  <TopBar
    unread={summary.total}
    syncing={false}
    lastSyncedAt={Math.floor(Date.now() / 1000) - 240}
    {nowMs}
    onRefresh={() => {}}
    onAddFeed={() => {}}
  />

  <div class="panes">
    <Sidebar
      {folders}
      {feeds}
      {summary}
      {activeFilter}
      onSelectFilter={(f) => (activeFilter = f)}
      onToggleFolder={toggleFolder}
    />

    <ArticleList
      {articles}
      {scope}
      {selectedId}
      {searchQuery}
      {searchActive}
      loading={false}
      {nowMs}
      onSelect={(id) => (selectedId = id)}
      onSearchInput={(q) => (searchQuery = q)}
      onSearchFocus={() => {
        searchActive = true;
        mode = "INSERT";
      }}
      onSearchBlur={() => {
        searchActive = false;
        mode = "NORMAL";
      }}
      onLoadMore={() => {}}
    />

    <Reader
      article={currentArticle}
      loading={false}
      {nowMs}
      onStar={() => {}}
      onToggleRead={() => {}}
      onSave={() => {}}
      onOpen={() => {}}
      onLinkClick={() => {}}
    />
  </div>

  <StatusBar {mode} {position} total={summary.total} />
</div>

<style>
  .app {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
  }

  .panes {
    flex: 1;
    display: flex;
    min-height: 0;
  }
</style>
