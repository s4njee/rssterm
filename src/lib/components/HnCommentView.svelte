<script lang="ts">
  import type { HnComment } from "../types";
  import HnCommentView from "./HnCommentView.svelte";

  interface Props {
    comment: HnComment;
    depth?: number;
    onLinkClick: (url: string) => void;
  }

  let { comment, depth = 0, onLinkClick }: Props = $props();

  let collapsed = $state(false);

  const hasChildren = $derived(comment.children.length > 0);
  const showReplyHint = $derived(comment.replyCount > 0 && comment.children.length === 0);
</script>

<div
  class="hn-comment-row"
  class:collapsed
  class:has-children={hasChildren}
  data-depth={depth}
>
  <button
    class="hn-threadline"
    aria-label={collapsed ? "Expand thread" : "Collapse thread"}
    aria-expanded={!collapsed}
    onclick={() => (collapsed = !collapsed)}
  >
    <span class="hn-threadline-line"></span>
  </button>

  <div class="hn-comment-main">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="hn-comment-meta"
      onclick={() => {
        if (hasChildren || collapsed) collapsed = !collapsed;
      }}
    >
      {#if hasChildren}
        <span class="hn-collapse-icon" aria-hidden="true">{collapsed ? "▸" : "▾"}</span>
      {/if}
      <em class="hn-author">{comment.author}</em>
      <span>·</span>
      <span>{comment.timeAgo}</span>
      {#if collapsed && hasChildren}
        <span>·</span>
        <span class="hn-collapsed-hint">{comment.replyCount || comment.children.length} repl{comment.replyCount === 1 ? "y" : "ies"} hidden</span>
      {:else if collapsed}
        <span>·</span>
        <span class="hn-collapsed-hint">collapsed</span>
      {:else if showReplyHint}
        <span>·</span>
        <span>{comment.replyCount} repl{comment.replyCount === 1 ? "y" : "ies"}</span>
      {/if}
    </div>

    {#if !collapsed}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="hn-comment-body"
        onclick={(e) => {
          const anchor = (e.target as HTMLElement).closest("a");
          if (anchor) {
            e.preventDefault();
            const href = anchor.getAttribute("href");
            if (href) onLinkClick(href);
          }
        }}
      >
        {@html comment.textHtml}
      </div>

      {#if hasChildren}
        <div class="hn-children">
          {#each comment.children as child, i (child.author + child.timeAgo + i)}
            <HnCommentView comment={child} depth={depth + 1} {onLinkClick} />
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .hn-comment-row {
    display: flex;
    align-items: stretch;
    gap: 0;
  }

  .hn-threadline {
    width: 18px;
    min-width: 18px;
    display: flex;
    justify-content: center;
    align-items: stretch;
    padding: 0;
    flex-shrink: 0;
    cursor: pointer;
    background: transparent;
    border: none;
  }

  .hn-threadline-line {
    width: 10px;
    max-width: 10px;
    background: var(--border);
    align-self: stretch;
  }

  .hn-threadline:hover .hn-threadline-line {
    background: var(--text-muted);
  }

  .hn-threadline:active .hn-threadline-line {
    background: var(--accent);
  }

  .hn-threadline:focus-visible {
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }

  .hn-comment-row.collapsed .hn-threadline-line {
    background: #1a1a1a;
  }

  .hn-comment-row.collapsed .hn-threadline:hover .hn-threadline-line {
    background: var(--text-muted);
    opacity: 1;
  }

  .hn-comment-main {
    flex: 1;
    min-width: 0;
    padding: 6px 0 6px 2px;
  }

  .hn-comment-row[data-depth="0"] > .hn-comment-main {
    background: var(--bg-panel);
    padding: 12px 14px;
  }

  .hn-comment-row:not([data-depth="0"]) > .hn-comment-main {
    padding-left: 10px;
  }

  .hn-children {
    margin-top: 14px;
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .hn-children :global(.hn-comment-row) {
    margin-bottom: 10px;
  }

  .hn-children :global(.hn-comment-row:last-child) {
    margin-bottom: 0;
  }

  .hn-comment-meta {
    font-size: var(--fs-meta);
    color: var(--text-faint);
    margin-bottom: 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    user-select: none;
  }

  .hn-comment-row.has-children .hn-comment-meta {
    cursor: pointer;
  }

  .hn-comment-row.has-children .hn-comment-meta:hover {
    color: var(--text-muted);
  }

  .hn-collapse-icon {
    font-size: 10px;
    color: var(--text-muted);
    display: inline-flex;
    width: 10px;
    justify-content: center;
  }

  .hn-comment-row.collapsed .hn-comment-meta {
    margin-bottom: 0;
    opacity: 0.85;
  }

  .hn-author {
    color: var(--text-secondary);
  }

  .hn-collapsed-hint {
    color: var(--text-muted);
    font-style: italic;
  }

  .hn-comment-body {
    font-size: var(--fs-list);
    line-height: 1.7;
    color: var(--text-body);
  }

  .hn-comment-body :global(p) {
    margin: 0 0 10px;
  }

  .hn-comment-body :global(p:last-child) {
    margin-bottom: 0;
  }

  .hn-comment-body :global(a) {
    color: var(--accent);
  }

  .hn-comment-body :global(code) {
    font-family: var(--font-mono);
    font-size: 12px;
  }

  .hn-comment-body :global(pre) {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    padding: 10px 12px;
    overflow-x: auto;
    font-size: 12px;
    margin: 8px 0;
  }
</style>
