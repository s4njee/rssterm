<script lang="ts">
  /**
   * The application root.
   *
   * Owns the single `AppStore`, decides which of the two layouts is showing,
   * and hosts everything that floats above them — the help overlay, the two
   * prompts, and the sidebar context menu.
   *
   * Both layouts render from the same store, so a resize across the breakpoint
   * keeps the filter, the selection and the scroll position: the narrow layout
   * is a different arrangement of this state, not a different mode.
   */
  import AddFeedModal from "./lib/components/AddFeedModal.svelte";
  import ArticleList from "./lib/components/ArticleList.svelte";
  import ContextMenu, { type MenuItem } from "./lib/components/ContextMenu.svelte";
  import HelpOverlay from "./lib/components/HelpOverlay.svelte";
  import NarrowLayout from "./lib/components/NarrowLayout.svelte";
  import PromptModal from "./lib/components/PromptModal.svelte";
  import Reader from "./lib/components/Reader.svelte";
  import SettingsModal from "./lib/components/SettingsModal.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import { installKeyboard } from "./lib/keyboard";
  import { AppStore } from "./lib/store.svelte";
  import type { Feed, Folder } from "./lib/types";

  const store = new AppStore();

  /** Below this the three panes stop fitting and the mobile design takes over. */
  const NARROW_QUERY = "(max-width: 899px)";
  let narrow = $state(window.matchMedia(NARROW_QUERY).matches);

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  $effect(() => {
    void store.init();
    const uninstallKeyboard = installKeyboard(store);

    const media = window.matchMedia(NARROW_QUERY);
    const onChange = (e: MediaQueryListEvent) => (narrow = e.matches);
    media.addEventListener("change", onChange);

    // Re-renders every relative timestamp ("18m" -> "19m", "synced 4m ago").
    const tick = setInterval(() => (store.nowMs = Date.now()), 30_000);

    return () => {
      uninstallKeyboard();
      media.removeEventListener("change", onChange);
      clearInterval(tick);
      store.destroy();
    };
  });

  function feedMenu(feed: Feed, x: number, y: number) {
    menu = {
      x,
      y,
      items: [
        {
          label: "mark feed read",
          action: () => void store.markScopeRead({ kind: "feed", id: feed.id }),
        },
        { label: "refresh", action: () => void store.refreshFeed(feed.id) },
        {
          label: "rename…",
          action: () => {
            store.prompt = {
              command: "rename",
              subject: feed.title,
              initialValue: feed.title,
              confirmLabel: "rename",
              onConfirm: (title) => void store.renameFeed(feed.id, title),
            };
          },
        },
        ...store.folders
          .filter((folder) => folder.id !== feed.folderId)
          .map((folder) => ({
            label: `move to ${folder.name}`,
            action: () => void store.moveFeed(feed.id, folder.id),
          })),
        ...(feed.folderId !== null
          ? [{ label: "move out of folder", action: () => void store.moveFeed(feed.id, null) }]
          : []),
        {
          label: "unsubscribe",
          danger: true,
          action: () => {
            // Irreversible: the articles go too, starred and saved included.
            store.prompt = {
              command: "unsubscribe",
              subject: feed.title,
              warning:
                "removes the feed and every article it brought, including starred and saved ones. this cannot be undone.",
              confirmLabel: "unsubscribe",
              danger: true,
              onConfirm: () => void store.removeFeed(feed.id),
            };
          },
        },
      ],
    };
  }

  function folderMenu(folder: Folder, x: number, y: number) {
    menu = {
      x,
      y,
      items: [
        {
          label: "mark folder read",
          action: () => void store.markScopeRead({ kind: "folder", id: folder.id }),
        },
        {
          label: "rename…",
          action: () => {
            store.prompt = {
              command: "rename",
              subject: folder.name,
              initialValue: folder.name,
              confirmLabel: "rename",
              onConfirm: (name) => void store.renameFolder(folder.id, name),
            };
          },
        },
        {
          label: "delete folder",
          danger: true,
          action: () => {
            store.prompt = {
              command: "delete folder",
              subject: folder.name,
              warning: "the feeds inside it are kept, and move out to the top level.",
              confirmLabel: "delete",
              danger: true,
              onConfirm: () => void store.deleteFolder(folder.id),
            };
          },
        },
      ],
    };
  }
</script>

{#if narrow}
  <NarrowLayout {store} />
{:else}
  <div class="app">
    <TopBar
      unread={store.summary.total}
      syncing={store.syncing}
      lastSyncedAt={store.lastSyncedAt}
      nowMs={store.nowMs}
      onRefresh={() => void store.refresh()}
      onAddFeed={() => (store.addFeedOpen = true)}
    />

    <div class="panes">
      <Sidebar
        folders={store.folders}
        feeds={store.feeds}
        summary={store.summary}
        activeFilter={store.activeFilter}
        onSelectFilter={(filter) => store.setFilter(filter)}
        onToggleFolder={(id) => void store.toggleFolder(id)}
        onFeedMenu={feedMenu}
        onFolderMenu={folderMenu}
      />

      <ArticleList
        articles={store.articles}
        scope={store.scope}
        selectedId={store.selectedId}
        searchQuery={store.searchQuery}
        searchActive={store.searchActive}
        unreadOnly={store.unreadOnly}
        loading={store.loadingList}
        nowMs={store.nowMs}
        onSelect={(id) => void store.select(id)}
        onSearchInput={(query) => store.setSearch(query)}
        onSearchFocus={() => store.focusSearch()}
        onSearchBlur={() => store.blurSearch()}
        onToggleUnreadOnly={() => store.toggleUnreadOnly()}
        onLoadMore={() => store.loadMore()}
      />

      <Reader
        article={store.currentArticle}
        loading={store.loadingArticle}
        nowMs={store.nowMs}
        onStar={() => void store.toggleStar()}
        onToggleRead={() => void store.toggleRead()}
        onSave={() => void store.toggleSaved()}
        onOpen={() => void store.openCurrent()}
        onLinkClick={(url) => void store.openUrl(url)}
      />
    </div>

    <StatusBar
      mode={store.mode}
      position={store.position}
      total={store.total}
      status={store.status}
      statusIsError={store.statusIsError}
    />
  </div>
{/if}

{#if store.helpOpen}
  <HelpOverlay onClose={() => (store.helpOpen = false)} />
{/if}

{#if store.addFeedOpen}
  <AddFeedModal
    folders={store.folders}
    onSubmit={(url, folderId) => store.addFeed(url, folderId)}
    onCreateFolder={(name) => store.createFolder(name)}
    onClose={() => (store.addFeedOpen = false)}
  />
{/if}

{#if store.settingsOpen}
  <SettingsModal
    settings={store.settings}
    onSave={(settings) => store.saveSettings(settings)}
    onClose={() => (store.settingsOpen = false)}
  />
{/if}

{#if store.prompt}
  <PromptModal
    request={store.prompt}
    onConfirm={(value) => {
      store.prompt?.onConfirm(value);
      store.prompt = null;
    }}
    onCancel={() => (store.prompt = null)}
  />
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onClose={() => (menu = null)} />
{/if}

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
