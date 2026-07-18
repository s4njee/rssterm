<script lang="ts">
  /**
   * One row in the article list.
   *
   * Shared by both layouts: the narrow layout re-spaces it through `:global`
   * overrides rather than duplicating the markup, so unread/read/selected
   * states only exist in one place.
   */
  import { relativeTime } from "../time";
  import type { ArticleListItem } from "../types";

  interface Props {
    article: ArticleListItem;
    selected: boolean;
    nowMs: number;
    onSelect: (id: number) => void;
  }

  let { article, selected, nowMs, onSelect }: Props = $props();
</script>

<button
  class="row"
  class:selected
  class:read={article.isRead}
  data-article-id={article.id}
  onclick={() => onSelect(article.id)}
>
  <span class="dot" aria-hidden="true">{article.isRead ? "○" : "●"}</span>
  <span class="content">
    <span class="title">
      {article.title}{#if article.isStarred}<span class="star" aria-label="starred"> ★</span>{/if}
    </span>
    <span class="meta">{article.feedTitle} · {relativeTime(article.publishedAt, nowMs)}</span>
  </span>
</button>

<style>
  .row {
    display: flex;
    gap: 10px;
    width: 100%;
    /* Selected rows swap 2px of padding for the accent border so the text
       does not shift as selection moves. */
    padding: 10px 16px 10px 18px;
  }

  .row.selected {
    padding-left: 16px;
    background: var(--accent-bg);
    border-left: 2px solid var(--accent);
  }

  .row:hover:not(.selected) {
    background: var(--accent-bg-neutral);
  }

  .dot {
    color: var(--accent);
    flex-shrink: 0;
    line-height: 1.4;
  }

  .row.read .dot {
    color: var(--dot-read);
  }

  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .title {
    color: var(--text-primary);
    line-height: 1.4;
    margin-bottom: 3px;
    text-wrap: pretty;
  }

  .row.read .title {
    color: var(--text-muted);
  }

  .row.selected .title {
    color: var(--text-strong);
  }

  .star {
    color: var(--accent);
  }

  .meta {
    color: var(--text-faint);
    font-size: var(--fs-meta);
  }

  .row.read .meta {
    color: var(--text-dim);
  }

  .row.selected .meta {
    color: var(--text-secondary);
  }
</style>
