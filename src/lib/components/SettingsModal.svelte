<script lang="ts">
  /**
   * The `$ set` prompt — the same shape as `$ add`, not a preferences window.
   *
   * Values are picked from a fixed list rather than typed. There are only two
   * settings, both with a handful of sensible answers, so a list is both less
   * code than a parser and less to learn than a syntax.
   */
  import { errorMessage } from "../api";
  import { RETENTION_CHOICES, SYNC_INTERVAL_CHOICES, type Settings } from "../types";

  interface Props {
    settings: Settings;
    onSave: (settings: Settings) => Promise<unknown>;
    onClose: () => void;
  }

  let { settings, onSave, onClose }: Props = $props();

  // A draft, so `esc` leaves the stored settings untouched. Seeding from the
  // prop once is correct: the prompt is mounted fresh every time it opens.
  // svelte-ignore state_referenced_locally
  let draft = $state({ ...settings });
  let busy = $state(false);
  let error = $state<string | null>(null);

  let firstField: HTMLSelectElement | undefined = $state();

  // Deferred a task for the same reason as the other prompts: focusing while
  // the opening keystroke is still dispatching lets it land in the control.
  $effect(() => {
    const timer = setTimeout(() => firstField?.focus(), 0);
    return () => clearTimeout(timer);
  });

  let changed = $derived(
    draft.syncIntervalMinutes !== settings.syncIntervalMinutes ||
      draft.retentionDays !== settings.retentionDays,
  );

  /** Warn before a save that will delete articles. */
  let shrinkingRetention = $derived(
    draft.retentionDays !== 0 &&
      (settings.retentionDays === 0 || draft.retentionDays < settings.retentionDays),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;

    busy = true;
    error = null;
    try {
      await onSave({ ...draft });
      onClose();
    } catch (e) {
      error = `! ${errorMessage(e)}`;
    } finally {
      busy = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="panel"
    role="dialog"
    tabindex="-1"
    aria-label="Settings"
    onclick={(e) => e.stopPropagation()}
  >
    <form onsubmit={submit}>
      <div class="line prompt-line">
        <span class="prompt" aria-hidden="true">$</span>
        <span class="cmd">set</span>
      </div>

      <div class="line">
        <label for="sync-interval">sync every</label>
        <select id="sync-interval" bind:this={firstField} bind:value={draft.syncIntervalMinutes} disabled={busy}>
          {#each SYNC_INTERVAL_CHOICES as choice (choice.value)}
            <option value={choice.value}>{choice.label}</option>
          {/each}
        </select>
      </div>

      <div class="line">
        <label for="retention">keep read for</label>
        <select id="retention" bind:value={draft.retentionDays} disabled={busy}>
          {#each RETENTION_CHOICES as choice (choice.value)}
            <option value={choice.value}>{choice.label}</option>
          {/each}
        </select>
      </div>

      <!-- Retention deletes things. Say so before the user finds out. -->
      <p class="hint" class:warn={shrinkingRetention}>
        {#if shrinkingRetention}
          saving deletes read articles older than this. starred and saved ones are always kept.
        {:else}
          starred, saved and unread articles are always kept.
        {/if}
      </p>

      {#if error}
        <div class="error">{error}</div>
      {/if}

      <div class="actions">
        <button class="chip" type="submit" disabled={busy || !changed}>
          {busy ? "saving…" : "↵ save"}
        </button>
        <button class="chip" type="button" onclick={onClose} disabled={busy}>esc cancel</button>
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
    width: 460px;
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

  .prompt-line {
    border-bottom: 1px solid var(--border);
    padding-bottom: 10px;
  }

  .prompt {
    color: var(--accent);
  }

  .cmd {
    color: var(--text-muted);
  }

  label {
    color: var(--text-muted);
    width: 110px;
  }

  select {
    color: var(--text-secondary);
    border: 1px solid var(--border);
    padding: 2px 6px;
    /* The native control would otherwise render as a light macOS popup. */
    appearance: none;
    background: var(--bg-app);
    padding-right: 20px;
  }

  select:focus {
    border-color: var(--accent);
    color: var(--text-primary);
  }

  .hint {
    margin: 0 0 12px;
    font-size: var(--fs-meta);
    color: var(--text-dim);
    line-height: 1.5;
  }

  .hint.warn {
    color: var(--text-muted);
  }

  .error {
    color: var(--error);
    font-size: var(--fs-meta);
    margin-bottom: 12px;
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

  .chip:disabled {
    color: var(--text-dim);
    cursor: default;
  }
</style>
