<script lang="ts">
  interface Props {
    /**
     * Article HTML. Already sanitized in Rust with ammonia (scripts, event
     * handlers and iframes stripped) before it is stored, so `{@html}` here is
     * rendering trusted-by-construction markup. Never pass raw feed content.
     */
    html: string;
    /** Links inside feed content open in the system browser, not the webview. */
    onLinkClick: (url: string) => void;
  }

  let { html, onLinkClick }: Props = $props();

  function handleClick(event: MouseEvent) {
    const anchor = (event.target as HTMLElement).closest("a");
    if (!anchor) return;
    event.preventDefault();
    const href = anchor.getAttribute("href");
    if (href) onLinkClick(href);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="body" onclick={handleClick}>
  {@html html}
</div>

<style>
  .body {
    font-size: var(--fs-body);
    line-height: 1.8;
    color: var(--text-body);
  }

  /* Feed-authored markup: selectors must be :global since the HTML is injected. */
  .body :global(p) {
    margin: 0 0 20px;
  }

  /* Headings wear their markdown prefix, per the handoff's terminal styling. */
  .body :global(h1),
  .body :global(h2),
  .body :global(h3),
  .body :global(h4) {
    margin: 34px 0 14px;
    font-size: 17px;
    font-weight: 700;
    color: var(--text-primary);
    line-height: 1.4;
  }

  .body :global(h2)::before {
    content: "## ";
  }

  .body :global(h3)::before {
    content: "### ";
  }

  .body :global(h4)::before {
    content: "#### ";
  }

  .body :global(blockquote) {
    margin: 28px 0;
    padding: 8px 0 8px 20px;
    border-left: 2px solid var(--accent);
    color: var(--text-primary);
    font-size: 16px;
    line-height: 1.6;
  }

  /*
   * The `> ` prefix has to land on the first line of text, so it hangs off
   * whichever element actually starts the quote: feeds wrap blockquote content
   * in <p> about as often as they leave it as a bare text node.
   */
  .body :global(blockquote > p:first-child)::before,
  .body :global(blockquote:not(:has(> p, > div, > ul, > ol, > blockquote)))::before {
    content: "> ";
  }

  .body :global(blockquote p:last-child) {
    margin-bottom: 0;
  }

  .body :global(a) {
    color: var(--accent);
  }

  .body :global(img) {
    max-width: 100%;
    height: auto;
    display: block;
    margin: 24px 0;
    border: 1px solid var(--border);
  }

  .body :global(figure) {
    margin: 24px 0;
  }

  .body :global(figcaption) {
    font-size: var(--fs-meta);
    color: var(--text-faint);
    margin-top: 8px;
  }

  .body :global(pre) {
    background: var(--bg-panel);
    border: 1px solid var(--border);
    padding: 14px 16px;
    overflow-x: auto;
    font-size: 13px;
    line-height: 1.6;
    margin: 0 0 20px;
  }

  .body :global(code) {
    font-family: var(--font-mono);
    font-size: 13px;
    color: var(--text-primary);
  }

  .body :global(pre code) {
    color: inherit;
  }

  .body :global(:not(pre) > code) {
    background: var(--accent-bg-neutral);
    padding: 1px 5px;
  }

  .body :global(ul),
  .body :global(ol) {
    margin: 0 0 20px;
    padding-left: 24px;
  }

  .body :global(li) {
    margin-bottom: 8px;
  }

  .body :global(ul) {
    list-style: none;
    padding-left: 16px;
  }

  .body :global(ul > li)::before {
    content: "- ";
    color: var(--text-muted);
  }

  .body :global(hr) {
    border: none;
    border-top: 1px solid var(--border);
    margin: 34px 0;
  }

  .body :global(table) {
    width: 100%;
    border-collapse: collapse;
    margin: 0 0 20px;
    font-size: var(--fs-list);
    display: block;
    overflow-x: auto;
  }

  .body :global(th),
  .body :global(td) {
    border: 1px solid var(--border);
    padding: 6px 10px;
    text-align: left;
  }

  .body :global(th) {
    color: var(--text-primary);
    font-weight: 700;
  }

  /* --- HN --- */

  .body :global(.hn-story-link) {
    margin-bottom: 8px;
  }

  .body :global(.hn-story-link a) {
    font-size: var(--fs-meta);
    color: var(--accent);
  }

  /* Carries the HN item id for on-demand comment fetching; not visible. */
  .body :global(.hn-item-id) {
    display: none;
  }

  /* Old cached HN articles kept the feed's "Comments" link inside this wrapper.
     New syncs drop it in Rust, but cached rows still have it — hide it. */
  .body :global(.hn-comments-link) {
    display: none;
  }
</style>
