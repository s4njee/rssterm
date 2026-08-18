<script lang="ts">
  /**
   * The reader's action row: star, mark read, save, open.
   *
   * Labels stay fixed and colour carries state, per the handoff ("Star →
   * toggles green ★"). `mark read` is the exception: it names an action whose
   * meaning inverts, which colour alone cannot express. `open` is disabled
   * outright when the feed gave the entry no link.
   */
  import type { ArticleFull } from "../types";

  interface Props {
    article: ArticleFull;
    onStar: () => void;
    onToggleRead: () => void;
    onSave: () => void;
    onOpen: () => void;
  }

  let { article, onStar, onToggleRead, onSave, onOpen }: Props = $props();
</script>

<div class="chips">
  <!--
    Labels stay fixed and colour carries the state, per the handoff ("Star →
    toggles green ★"). `mark read` is the exception: it names an action whose
    meaning inverts, which colour alone cannot express.
  -->
  <button class="chip" class:on={article.isStarred} onclick={onStar}>★ star</button>
  <button class="chip" onclick={onToggleRead}>
    ✓ mark {article.isRead ? "unread" : "read"}
  </button>
  <button class="chip" class:on={article.isSaved} onclick={onSave}>↓ save</button>
  <button class="chip" onclick={onOpen} disabled={!article.url}>↗ open</button>
</div>

<style>
  .chips {
    display: flex;
    gap: 8px;
    margin-bottom: 17px;
    font-size: var(--fs-ui);
    flex-wrap: wrap;
  }

  .chip {
    padding: 3px 10px;
    border: 1px solid var(--border);
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .chip:hover:not(:disabled) {
    border-color: var(--text-muted);
    color: var(--text-primary);
  }

  .chip.on {
    color: var(--accent);
  }

  .chip:disabled {
    color: var(--text-dim);
    cursor: default;
  }
</style>
