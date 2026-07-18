<script lang="ts">
  /**
   * The `$ add` prompt.
   *
   * Accepts either a feed URL or a plain site URL — the backend discovers the
   * feed from the page — so the field is deliberately forgiving about what is
   * pasted into it.
   *
   * `onSubmit` is expected to throw on failure rather than swallow it: a bad
   * URL is ordinary user input, so the error shows inline and the typed text
   * survives for correction instead of the prompt closing on a silent no-op.
   */
  import { errorMessage } from "../api";
  import type { Folder } from "../types";

  interface Props {
    folders: Folder[];
    onSubmit: (url: string, folderId: number | null) => Promise<unknown>;
    onCreateFolder: (name: string) => Promise<number>;
    onClose: () => void;
  }

  let { folders, onSubmit, onCreateFolder, onClose }: Props = $props();

  let url = $state("");
  let folderId = $state<number | null>(null);
  let newFolder = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let input: HTMLInputElement | undefined = $state();

  // Deferred a task for the same reason as the search box: the modal opens from
  // the `a` keydown, and focusing mid-dispatch lets that "a" land in the field.
  $effect(() => {
    const timer = setTimeout(() => input?.focus(), 0);
    return () => clearTimeout(timer);
  });

  /** Sentinel for the "new folder…" option, which reveals a name field. */
  const NEW_FOLDER = -1;

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !url.trim()) return;

    busy = true;
    error = null;
    try {
      let target = folderId;
      if (target === NEW_FOLDER) {
        if (!newFolder.trim()) {
          error = "! name the new folder";
          return;
        }
        target = await onCreateFolder(newFolder.trim());
      }
      await onSubmit(url.trim(), target);
      onClose();
    } catch (e) {
      // Feed errors are expected input errors, not crashes: show why and let
      // the user correct the URL without losing what they typed.
      error = `! ${errorMessage(e)}`;
    } finally {
      busy = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="panel" role="dialog" tabindex="-1" aria-label="Add feed" onclick={(e) => e.stopPropagation()}>
    <form onsubmit={submit}>
      <div class="line">
        <span class="prompt" aria-hidden="true">$</span>
        <span class="cmd">add</span>
        <input
          bind:this={input}
          bind:value={url}
          class="url"
          type="text"
          placeholder="https://example.com/feed.xml  — or just the site"
          spellcheck="false"
          autocomplete="off"
          autocapitalize="off"
          disabled={busy}
        />
      </div>

      <div class="line">
        <span class="label">folder</span>
        <select bind:value={folderId} disabled={busy}>
          <option value={null}>(none)</option>
          {#each folders as folder (folder.id)}
            <option value={folder.id}>{folder.name}</option>
          {/each}
          <option value={NEW_FOLDER}>+ new folder…</option>
        </select>
        {#if folderId === NEW_FOLDER}
          <input
            bind:value={newFolder}
            class="new-folder"
            type="text"
            placeholder="name"
            spellcheck="false"
            disabled={busy}
          />
        {/if}
      </div>

      {#if error}
        <div class="error">{error}</div>
      {/if}

      <div class="actions">
        <button class="chip" type="submit" disabled={busy || !url.trim()}>
          {busy ? "fetching…" : "↵ subscribe"}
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
    width: 560px;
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

  .label {
    color: var(--text-muted);
    width: 48px;
  }

  .url {
    flex: 1;
    color: var(--text-primary);
    caret-color: var(--accent);
    border-bottom: 1px solid var(--border);
    padding-bottom: 3px;
    min-width: 0;
  }

  .url::placeholder,
  .new-folder::placeholder {
    color: var(--text-dim);
  }

  .url:focus {
    border-bottom-color: var(--accent);
  }

  select,
  .new-folder {
    color: var(--text-secondary);
    border: 1px solid var(--border);
    padding: 2px 6px;
  }

  select {
    /* The native control would otherwise render as a light macOS popup. */
    appearance: none;
    background: var(--bg-app);
    padding-right: 20px;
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
