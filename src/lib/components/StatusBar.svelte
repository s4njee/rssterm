<script lang="ts">
  export type VimMode = "NORMAL" | "INSERT";

  interface Props {
    mode: VimMode;
    /** 1-based index of the selected article, or 0 when nothing is selected. */
    position: number;
    total: number;
    /** Transient message; replaces the keybind legend while set. */
    status?: string | null;
    /** Failures are coloured; confirmations are not. */
    statusIsError?: boolean;
  }

  let { mode, position, total, status = null, statusIsError = false }: Props = $props();

  // A reminder of the common keys, not a catalogue — `?` is the full list.
  // `d` earns a slot because save-for-later is otherwise undiscoverable: it has
  // a sidebar filter with no visible way to put anything in it.
  const legend = [
    { key: "j/k", label: "move" },
    { key: "o", label: "open" },
    { key: "s", label: "star" },
    { key: "d", label: "save" },
    { key: "m", label: "mark read" },
    { key: "?", label: "help" },
  ];
</script>

<footer class="statusbar">
  <span class="mode" class:insert={mode === "INSERT"}>{mode}</span>
  <span>{position} of {total}</span>
  <div class="spacer"></div>

  {#if status}
    <span class="status" class:error={statusIsError}>{status}</span>
  {:else}
    {#each legend as item (item.key)}
      <span><span class="key">{item.key}</span> {item.label}</span>
    {/each}
  {/if}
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

  .status {
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status.error {
    color: var(--error);
  }

  .spacer {
    flex: 1;
  }
</style>
