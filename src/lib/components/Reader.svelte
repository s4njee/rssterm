<script lang="ts">
  /**
   * The reader pane: breadcrumb, kicker, title, byline, actions, body.
   *
   * Renders whatever the feed provided — `contentHtml` if there is any, else
   * the summary, else a prompt to open the original. The body arrives already
   * sanitized from Rust; see `ArticleBody`.
   */
  import ActionChips from "./ActionChips.svelte";
  import ArticleBody from "./ArticleBody.svelte";
  import { readingTime, relativeTime } from "../time";
  import { fetchHnComments } from "../api";
  import type { ArticleFull, HnCommentsResponse, HnComment } from "../types";

  interface Props {
    article: ArticleFull | null;
    loading: boolean;
    nowMs: number;
    onStar: () => void;
    onToggleRead: () => void;
    onSave: () => void;
    onOpen: () => void;
    onLinkClick: (url: string) => void;
  }

  let { article, loading, nowMs, onStar, onToggleRead, onSave, onOpen, onLinkClick }: Props =
    $props();

  /** `calm-interfaces.md` — the breadcrumb's file-ish tail. */
  function slug(title: string): string {
    const base = title
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .split("-")
      .slice(0, 3)
      .join("-");
    return `${base || "article"}.md`;
  }

  let breadcrumb = $derived(
    article ? [article.feedTitle, article.folderName, slug(article.title)].filter(Boolean).join(" / ") : "",
  );
  let byline = $derived(
    article
      ? [
          article.author ? `@${article.author}` : null,
          readingTime(article.contentHtml),
          article.publishedAt ? `${relativeTime(article.publishedAt, nowMs)} ago` : null,
        ].filter(Boolean)
      : [],
  );
  let bodyHtml = $derived(article?.contentHtml || article?.summary || "");

  let isHnArticle = $derived(
    !!article && (bodyHtml.includes("ycombinator.com/item?id=") || article.feedTitle.toLowerCase().includes("hacker news")),
  );

  let hnComments: HnCommentsResponse | null = $state(null);
  let hnCommentsLoading = $state(false);
  let hnCommentsArticleId: number | null = $state(null);

  $effect(() => {
    const id = article?.id ?? null;
    if (!id || !isHnArticle) {
      hnComments = null;
      hnCommentsArticleId = null;
      return;
    }
    if (hnCommentsArticleId === id) return;
    hnCommentsArticleId = id;
    hnComments = null;
    hnCommentsLoading = true;
    fetchHnComments(id)
      .then((result) => {
        if (hnCommentsArticleId === id) {
          hnComments = result;
        }
      })
      .catch(() => {
        if (hnCommentsArticleId === id) {
          hnComments = null;
        }
      })
      .finally(() => {
        if (hnCommentsArticleId === id) {
          hnCommentsLoading = false;
        }
      });
  });

  let pane: HTMLElement | undefined = $state();
  let scrolledArticleId: number | null = null;

  /**
   * Start each article at the top. Without this the pane keeps the previous
   * article's offset, so opening a short story after a long one can land you
   * in the middle of it — or past its end, on a blank screen.
   */
  $effect(() => {
    const id = article?.id ?? null;
    // Reading `article` at all makes the whole object a dependency, so this
    // effect also re-runs when a star or read toggle replaces it. Only an
    // actual change of article may throw away where the reader is scrolled to.
    if (id === scrolledArticleId) return;
    scrolledArticleId = id;
    pane?.scrollTo({ top: 0, behavior: "instant" });
  });
</script>

{#snippet renderComment(comment: HnComment)}
  <div class="hn-comment">
    <div class="hn-comment-meta">
      <em class="hn-author">{comment.author}</em>
      <span>·</span>
      <span>{comment.timeAgo}</span>
      {#if comment.replyCount > 0 && comment.children.length === 0}
        <span>·</span>
        <span>{comment.replyCount} repl{comment.replyCount === 1 ? "y" : "ies"}</span>
      {/if}
    </div>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="hn-comment-body" onclick={(e) => {
      const anchor = (e.target as HTMLElement).closest("a");
      if (anchor) { e.preventDefault(); const href = anchor.getAttribute("href"); if (href) onLinkClick(href); }
    }}>
      {@html comment.textHtml}
    </div>
    {#if comment.children.length > 0}
      <div class="hn-children">
        {#each comment.children as child}
          {@render renderComment(child)}
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<article class="reader scroll" bind:this={pane} data-reader-scroll>
  {#if loading}
    <div class="placeholder">loading…</div>
  {:else if !article}
    <div class="placeholder">no article selected — j/k to navigate, enter to read</div>
  {:else}
    <div class="content">
      <div class="breadcrumb">{breadcrumb}</div>

      {#if article.folderName}
        <div class="kicker"># {article.folderName.toUpperCase()}</div>
      {/if}

      <h1>{article.title}</h1>

      {#if byline.length}
        <div class="byline">
          {#each byline as part, i}
            {#if i > 0}<span aria-hidden="true">·</span>{/if}
            <span class:author={i === 0 && !!article.author}>{part}</span>
          {/each}
        </div>
      {/if}

      <ActionChips {article} {onStar} {onToggleRead} {onSave} {onOpen} />

      {#if bodyHtml}
        <ArticleBody html={bodyHtml} {onLinkClick} />
      {:else}
        <div class="placeholder inline">
          this feed provides no content — press [o] to open the original
        </div>
      {/if}

      {#if isHnArticle}
        <div class="hn-comments-section">
          {#if hnCommentsLoading}
            <div class="hn-loading">loading comments…</div>
          {:else if hnComments && hnComments.comments.length > 0}
            <div class="hn-comments-header">
              <span class="hn-comments-count">{hnComments.total} comments</span>
              <a class="hn-link" href={hnComments.hnUrl} onclick={(e) => { e.preventDefault(); onLinkClick(hnComments!.hnUrl); }}>view on HN ↗</a>
            </div>
            {#each hnComments.comments as comment}
              {@render renderComment(comment)}
            {/each}
          {:else if hnComments && hnComments.total === 0}
            <div class="hn-loading">no comments yet</div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .reader {
    flex: 1;
    min-width: 0;
  }

  .content {
    padding: 40px 56px 80px;
    max-width: var(--reader-max-w);
  }

  .breadcrumb {
    color: var(--text-faint);
    font-size: var(--fs-ui);
    margin-bottom: 22px;
    word-break: break-word;
  }

  .kicker {
    color: var(--accent);
    font-size: var(--fs-ui);
    letter-spacing: 0.08em;
    margin-bottom: 14px;
  }

  h1 {
    margin: 0 0 18px;
    font-weight: 700;
    font-size: 30px;
    line-height: 1.25;
    letter-spacing: -0.02em;
    color: var(--text-strong);
    text-wrap: pretty;
  }

  .byline {
    font-size: 12.5px;
    color: var(--text-muted);
    margin-bottom: 26px;
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  .byline .author {
    color: var(--text-secondary);
  }

  .placeholder {
    padding: 40px 56px;
    color: var(--text-dim);
    font-size: var(--fs-list);
  }

  .placeholder.inline {
    padding: 0;
  }

  .hn-comments-section {
    margin-top: 38px;
    padding-top: 24px;
    border-top: 1px solid var(--border);
  }

  .hn-loading {
    color: var(--text-dim);
    font-size: var(--fs-list);
    padding: 8px 0;
  }

  .hn-comments-header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 18px;
  }

  .hn-comments-count {
    font-weight: 700;
    font-size: 15px;
    color: var(--text-primary);
  }

  .hn-link {
    font-size: var(--fs-meta);
    color: var(--accent);
  }

  .hn-comment {
    margin-bottom: 18px;
    padding: 12px 14px;
    background: var(--bg-panel);
    border: 1px solid var(--border);
  }

  .hn-children {
    margin-top: 14px;
    margin-left: 16px;
    padding-left: 14px;
    border-left: 2px solid var(--border);
  }

  .hn-children .hn-comment {
    margin-bottom: 14px;
    background: transparent;
    border: none;
    padding: 8px 0;
  }

  .hn-children .hn-comment:last-child {
    margin-bottom: 0;
  }

  .hn-comment-meta {
    font-size: var(--fs-meta);
    color: var(--text-faint);
    margin-bottom: 8px;
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .hn-author {
    color: var(--text-secondary);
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
