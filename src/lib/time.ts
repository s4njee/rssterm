/** Compact relative timestamps in the handoff's style: `18m`, `2h`, `1d`. */

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;
const MONTH = 30 * DAY;
const YEAR = 365 * DAY;

/**
 * @param unixSeconds article/sync timestamp, or null when unknown
 * @param nowMs injectable for tests
 */
export function relativeTime(unixSeconds: number | null, nowMs: number = Date.now()): string {
  if (unixSeconds === null) return "—";

  const diff = Math.floor(nowMs / 1000) - unixSeconds;
  // Feeds routinely publish timestamps a little in the future (clock skew,
  // scheduled posts). Treat anything not yet past as "now" rather than "-3m".
  if (diff < MINUTE) return "now";
  if (diff < HOUR) return `${Math.floor(diff / MINUTE)}m`;
  if (diff < DAY) return `${Math.floor(diff / HOUR)}h`;
  if (diff < WEEK) return `${Math.floor(diff / DAY)}d`;
  if (diff < MONTH) return `${Math.floor(diff / WEEK)}w`;
  if (diff < YEAR) return `${Math.floor(diff / MONTH)}mo`;
  return `${Math.floor(diff / YEAR)}y`;
}

/** Top bar: `synced 4m ago`. */
export function syncedLabel(unixSeconds: number | null, nowMs: number = Date.now()): string {
  if (unixSeconds === null) return "never synced";
  const rel = relativeTime(unixSeconds, nowMs);
  return rel === "now" ? "synced just now" : `synced ${rel} ago`;
}

/** Byline: `8 min` read, estimated at 220 wpm from the article text. */
export function readingTime(html: string | null): string | null {
  if (!html) return null;
  const text = html.replace(/<[^>]*>/g, " ");
  const words = text.split(/\s+/).filter(Boolean).length;
  if (words === 0) return null;
  return `${Math.max(1, Math.round(words / 220))} min`;
}
