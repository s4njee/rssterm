/**
 * Typed wrappers over the Tauri commands in `src-tauri/src/commands.rs`.
 * Nothing else in the frontend should call `invoke` directly.
 */
import { invoke } from "@tauri-apps/api/core";
import type {
  ArticleFull,
  ArticleListItem,
  Feed,
  Filter,
  Folder,
  ImportReport,
  Settings,
  SettingsSaved,
  UnreadSummary,
} from "./types";

/** The shape `AppError` serializes to. */
export interface ApiError {
  kind:
    | "db"
    | "network"
    | "parse"
    | "noFeedFound"
    | "invalidUrl"
    | "duplicateFeed"
    | "notFound"
    | "other";
  message: string;
}

export function isApiError(value: unknown): value is ApiError {
  return typeof value === "object" && value !== null && "kind" in value && "message" in value;
}

/** Human-readable text for an unknown thrown value. */
export function errorMessage(error: unknown): string {
  if (isApiError(error)) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
}

/* ---- reads ---- */

export const listFolders = () => invoke<Folder[]>("list_folders");

export const listFeeds = () => invoke<Feed[]>("list_feeds");

export const unreadSummary = () => invoke<UnreadSummary>("unread_summary");

/** `keepId` pins one article into the results even under `unreadOnly`. */
export const listArticles = (
  filter: Filter,
  search: string,
  unreadOnly: boolean,
  keepId: number | null,
  limit: number,
  offset: number,
) =>
  invoke<ArticleListItem[]>("list_articles", {
    filter,
    search: search.trim() || null,
    unreadOnly,
    keepId,
    limit,
    offset,
  });

/** Total rows matching the same query, for the status bar's `x of N`. */
export const countArticles = (
  filter: Filter,
  search: string,
  unreadOnly: boolean,
  keepId: number | null,
) =>
  invoke<number>("count_articles", {
    filter,
    search: search.trim() || null,
    unreadOnly,
    keepId,
  });

export const getArticle = (id: number) => invoke<ArticleFull>("get_article", { id });

/* ---- article state ---- */

export const setRead = (ids: number[], read: boolean) => invoke<void>("set_read", { ids, read });

export const markFilterRead = (filter: Filter) => invoke<number>("mark_filter_read", { filter });

/** Returns the new starred state. */
export const toggleStar = (id: number) => invoke<boolean>("toggle_star", { id });

/** Returns the new saved state. */
export const toggleSaved = (id: number) => invoke<boolean>("toggle_saved", { id });

/* ---- feeds & folders ---- */

export const addFeed = (url: string, folderId: number | null) =>
  invoke<Feed>("add_feed", { url, folderId });

export const removeFeed = (id: number) => invoke<void>("remove_feed", { id });

export const renameFeed = (id: number, title: string) => invoke<void>("rename_feed", { id, title });

export const moveFeed = (id: number, folderId: number | null) =>
  invoke<void>("move_feed", { id, folderId });

export const createFolder = (name: string) => invoke<number>("create_folder", { name });

export const setFolderCollapsed = (id: number, collapsed: boolean) =>
  invoke<void>("set_folder_collapsed", { id, collapsed });

export const renameFolder = (id: number, name: string) =>
  invoke<void>("rename_folder", { id, name });

export const deleteFolder = (id: number) => invoke<void>("delete_folder", { id });

/* ---- sync ---- */

export const refreshAll = () => invoke<void>("refresh_all");

/** Refreshes one feed, ignoring any backoff — this is the user asking. */
export const refreshFeed = (id: number) => invoke<void>("refresh_feed", { id });

/* ---- opml ---- */

export const importOpml = (path: string) => invoke<ImportReport>("import_opml", { path });

export const exportOpml = () => invoke<string>("export_opml");

/* ---- settings ---- */

export const getSettings = () => invoke<Settings>("get_settings");

/** Saves and applies retention immediately; reports what was actually stored. */
export const setSettings = (settings: Settings) =>
  invoke<SettingsSaved>("set_settings", { settings });

/* ---- misc ---- */

export const openInBrowser = (url: string) => invoke<void>("open_in_browser", { url });

export const getUiState = (key: string) => invoke<string | null>("get_ui_state", { key });

export const setUiState = (key: string, value: string) =>
  invoke<void>("set_ui_state", { key, value });
