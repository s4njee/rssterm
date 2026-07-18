<script lang="ts">
  /**
   * The `?` overlay, listing every binding in `KEYMAP`.
   *
   * The list is generated from the same array the keyboard controller is
   * written against, so a binding cannot be added without appearing here.
   */
  import { KEYMAP } from "../keyboard";

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();
</script>

<!-- The backdrop is a click target for dismissal; Escape is handled by the
     global key map, so this needs no key handler of its own. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="panel" role="dialog" tabindex="-1" aria-label="Keyboard shortcuts" onclick={(e) => e.stopPropagation()}>
    <div class="header">
      <span class="prompt" aria-hidden="true">$</span>
      <span class="title">man rssterm</span>
      <span class="dismiss">[esc]</span>
    </div>

    <dl class="keys">
      {#each KEYMAP as binding (binding.key)}
        <dt>{binding.key}</dt>
        <dd>{binding.label}</dd>
      {/each}
    </dl>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(10, 11, 10, 0.8);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 10;
  }

  .panel {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    min-width: 420px;
    max-width: 90vw;
    max-height: 80vh;
    overflow-y: auto;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
    height: var(--list-header-h);
    border-bottom: 1px solid var(--border);
    font-size: var(--fs-ui);
  }

  .prompt {
    color: var(--accent);
  }

  .title {
    color: var(--text-secondary);
    flex: 1;
  }

  .dismiss {
    color: var(--text-dim);
  }

  .keys {
    margin: 0;
    padding: 16px;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 20px;
    font-size: var(--fs-list);
  }

  dt {
    color: var(--accent);
    text-align: right;
  }

  dd {
    margin: 0;
    color: var(--text-secondary);
  }
</style>
