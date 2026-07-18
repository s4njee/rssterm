<script lang="ts">
  /**
   * The `$ <command>` prompt used for renames and destructive confirmations.
   *
   * Exists because the native dialogs do not work in this webview, and failed
   * in the worst possible way: `window.prompt` returns null without showing
   * anything, so rename silently did nothing, and `window.confirm` returns
   * *true* without showing anything, so "unsubscribe" destroyed a feed and all
   * its articles with no confirmation at all.
   *
   * Tauri's dialog plugin has `ask`/`confirm` but no text input, and a native
   * sheet would look foreign here anyway, so this follows `$ add` and `$ set`.
   */
  import type { PromptRequest } from "../types";

  interface Props {
    request: PromptRequest;
    onConfirm: (value: string) => void;
    onCancel: () => void;
  }

  let { request, onConfirm, onCancel }: Props = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(request.initialValue ?? "");
  let input: HTMLInputElement | undefined = $state();

  // Deferred a task like the other prompts: focusing while the opening
  // keystroke is still dispatching lets that key land in the field.
  $effect(() => {
    const timer = setTimeout(() => input?.select(), 0);
    return () => clearTimeout(timer);
  });

  let needsValue = $derived(request.initialValue !== undefined);
  let canConfirm = $derived(!needsValue || value.trim().length > 0);

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (canConfirm) onConfirm(value.trim());
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onCancel}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="panel"
    role="dialog"
    tabindex="-1"
    aria-label={request.command}
    onclick={(e) => e.stopPropagation()}
  >
    <form onsubmit={submit}>
      <div class="line">
        <span class="prompt" aria-hidden="true">$</span>
        <span class="cmd">{request.command}</span>
        <span class="subject">{request.subject}</span>
      </div>

      {#if needsValue}
        <!-- svelte-ignore a11y_autofocus -->
        <input
          bind:this={input}
          bind:value
          class="value"
          type="text"
          spellcheck="false"
          autocomplete="off"
        />
      {/if}

      {#if request.warning}
        <p class="warning">{request.warning}</p>
      {/if}

      <div class="actions">
        <button class="chip" class:danger={request.danger} type="submit" disabled={!canConfirm}>
          ↵ {request.confirmLabel}
        </button>
        <button class="chip" type="button" onclick={onCancel}>esc cancel</button>
      </div>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(10, 11, 10, 0.8);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 14vh;
    z-index: 10;
  }

  .panel {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    width: 480px;
    max-width: 92vw;
    padding: 16px;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-list);
    margin-bottom: 12px;
  }

  .prompt {
    color: var(--accent);
  }

  .cmd {
    color: var(--text-muted);
  }

  .subject {
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .value {
    width: 100%;
    color: var(--text-primary);
    caret-color: var(--accent);
    border-bottom: 1px solid var(--border);
    padding-bottom: 3px;
    margin-bottom: 12px;
    font-size: var(--fs-list);
  }

  .value:focus {
    border-bottom-color: var(--accent);
  }

  .warning {
    margin: 0 0 12px;
    font-size: var(--fs-meta);
    color: var(--text-muted);
    line-height: 1.5;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .chip {
    padding: 3px 10px;
    border: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: var(--fs-ui);
  }

  .chip:hover:not(:disabled) {
    border-color: var(--text-muted);
    color: var(--text-primary);
  }

  .chip.danger {
    color: var(--error);
  }

  .chip:disabled {
    color: var(--text-dim);
    cursor: default;
  }
</style>
