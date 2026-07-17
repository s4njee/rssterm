<script lang="ts">
  /**
   * The handoff's `[r]efresh` affordance: bracketed key in `--text-secondary`,
   * brackets and label in `--text-muted`. Clickable when given an `onclick`.
   */
  interface Props {
    /** The bound key, shown inside the brackets. */
    key: string;
    /** Text following the brackets, e.g. `efresh` for `[r]efresh`. */
    label: string;
    onclick?: () => void;
  }

  let { key, label, onclick }: Props = $props();
</script>

{#if onclick}
  <button class="hint" {onclick} title="{key} — {key}{label}">
    [<span class="key">{key}</span>]{label}
  </button>
{:else}
  <span class="hint">[<span class="key">{key}</span>]{label}</span>
{/if}

<style>
  .hint {
    color: var(--text-muted);
    font-size: var(--fs-ui);
    white-space: nowrap;
  }

  button.hint:hover .key {
    color: var(--accent);
  }

  .key {
    color: var(--text-secondary);
  }
</style>
