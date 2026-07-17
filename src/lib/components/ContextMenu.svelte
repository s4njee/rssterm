<script lang="ts">
  export interface MenuItem {
    label: string;
    action: () => void;
    /** Renders in the error colour, for destructive items. */
    danger?: boolean;
  }

  interface Props {
    x: number;
    y: number;
    items: MenuItem[];
    onClose: () => void;
  }

  let { x, y, items, onClose }: Props = $props();

  let menu: HTMLDivElement | undefined = $state();
  /** Null until measured; falls back to the raw click point for first paint. */
  let clamped = $state<{ x: number; y: number } | null>(null);

  /** Keep the menu on screen when opened near an edge. */
  $effect(() => {
    // Read x/y here so re-opening at a new point re-clamps.
    const [px, py] = [x, y];
    if (!menu) return;
    const rect = menu.getBoundingClientRect();
    clamped = {
      x: Math.min(px, window.innerWidth - rect.width - 4),
      y: Math.min(py, window.innerHeight - rect.height - 4),
    };
  });

  let position = $derived(clamped ?? { x, y });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose} oncontextmenu={(e) => (e.preventDefault(), onClose())}></div>

<div class="menu" bind:this={menu} style="left: {position.x}px; top: {position.y}px" role="menu">
  {#each items as item (item.label)}
    <button
      class="item"
      class:danger={item.danger}
      role="menuitem"
      onclick={() => {
        item.action();
        onClose();
      }}
    >
      {item.label}
    </button>
  {/each}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .menu {
    position: fixed;
    z-index: 21;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    min-width: 160px;
    padding: 4px 0;
    font-size: var(--fs-list);
  }

  .item {
    display: block;
    width: 100%;
    padding: 4px 12px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .item:hover {
    background: var(--accent-bg-neutral);
    color: var(--text-primary);
  }

  .item.danger {
    color: var(--error);
  }
</style>
