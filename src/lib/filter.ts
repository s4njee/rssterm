import type { Feed, Filter, Folder } from "./types";

/**
 * Structural equality for two filters — `Filter` is a plain object, so `===`
 * would report the same feed selected twice as a change and reload the list.
 *
 * Only `kind` and, for feed/folder filters, `id` count.
 */
export function filterEquals(a: Filter, b: Filter): boolean {
  if (a.kind !== b.kind) return false;
  if ((a.kind === "feed" && b.kind === "feed") || (a.kind === "folder" && b.kind === "folder")) {
    return a.id === b.id;
  }
  return true;
}

/**
 * Human label for a filter — used by the list header (`$ grep <scope> --unread`)
 * and the narrow layout's `~/feeds/<scope>` path.
 */
export function filterLabel(filter: Filter, feeds: Feed[], folders: Folder[]): string {
  switch (filter.kind) {
    case "all":
      return "all";
    case "starred":
      return "starred";
    case "saved":
      return "read later";
    case "feed":
      return feeds.find((f) => f.id === filter.id)?.title ?? "unknown feed";
    case "folder":
      return folders.find((f) => f.id === filter.id)?.name ?? "unknown folder";
  }
}
