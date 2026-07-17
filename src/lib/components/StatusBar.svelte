<script lang="ts">
  export type VimMode = "NORMAL" | "INSERT";

  interface Props {
    mode: VimMode;
    /** 1-based index of the selected article, or 0 when nothing is selected. */
    position: number;
    total: number;
  }

  let { mode, position, total }: Props = $props();

  const legend = [
    { key: "j/k", label: "move" },
    { key: "o", label: "open" },
    { key: "s", label: "star" },
    { key: "m", label: "mark read" },
    { key: "?", label: "help" },
  ];
</script>

<footer class="statusbar">
  <span class="mode" class:insert={mode === "INSERT"}>{mode}</span>
  <span>{position} of {total}</span>
  <div class="spacer"></div>
  {#each legend as item (item.key)}
    <span><span class="key">{item.key}</span> {item.label}</span>
  {/each}
</footer>

<style>
  .statusbar {
    height: var(--statusbar-h);
    flex-shrink: 0;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    padding: 0 16px;
    gap: 20px;
    font-size: var(--fs-status);
    color: var(--text-faint);
    background: var(--bg-app);
  }

  .mode {
    color: var(--accent);
  }

  .mode.insert {
    color: var(--text-primary);
  }

  .key {
    color: var(--text-secondary);
  }

  .spacer {
    flex: 1;
  }
</style>
