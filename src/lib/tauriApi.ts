import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Action as UiAction, Filter as UiFilter } from "../store/useStore";

// ---------------------------------------------------------------------------
// Types mirrored from src-tauri/src/models.rs
// ---------------------------------------------------------------------------

export interface JobFilter {
  type: string;
  value: string | string[];
}

export interface JobAction {
  type: string;
  value?: string;
  renameMode?: "template" | "replace" | "number_sequential";
  find?: string;
  replace?: string;
  padding?: number;
  prefix?: string;
  suffix?: string;
}

export interface Job {
  path: string;
  filters: JobFilter[];
  actions: JobAction[];
}

export type EntryStatus = "matched" | "ignored" | "done" | "error";

export interface Entry {
  original: string;
  status: EntryStatus;
  is_dir: boolean;
  result?: string;
  copies?: string[];
  deleted: boolean;
  error?: string;
}

export interface Report {
  entries: Entry[];
  matched: number;
  total: number;
  errors: number;
}

export interface DirectoryInfo {
  path: string;
  file_count: number;
  folder_count: number;
}

export interface Interpretation {
  job: Job;
  source: "ai" | "offline";
  notice?: string | null;
}

export type ProviderId = "offline" | "groq" | "openai" | "ollama" | "custom";

export interface AiSettings {
  provider: ProviderId;
  apiKey: string;
  model: string;
  baseUrl: string;
  shareFileNames: boolean;
}

// ---------------------------------------------------------------------------
// IPC
// ---------------------------------------------------------------------------

export const inDesktopApp = (): boolean => typeof window !== "undefined" && isTauri();

function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inDesktopApp()) {
    return Promise.reject(new Error("This action is only available in the TinkerSet desktop app."));
  }
  return invoke<T>(command, args);
}

export const previewJob = (job: Job) => call<Report>("preview_job", { job });
export const executeJob = (job: Job) => call<Report>("execute_job", { job });
export const scanDirectory = (path: string) => call<DirectoryInfo>("scan_directory", { path });
export const interpretPrompt = (prompt: string, path: string) =>
  call<Interpretation>("interpret_prompt", { prompt, path });
export const getSettings = () => call<AiSettings>("get_settings");
export const saveSettings = (settings: AiSettings) => call<void>("save_settings", { settings });

export async function pickFolder(title = "Select folder"): Promise<string | null> {
  if (!inDesktopApp()) {
    return window.prompt("Folder path:")?.trim() || null;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({ directory: true, multiple: false, title });
  return typeof selected === "string" ? selected : null;
}

export async function startWindowDrag(): Promise<void> {
  if (!inDesktopApp()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().startDragging();
}

export async function toggleMaximize(): Promise<void> {
  if (!inDesktopApp()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().toggleMaximize();
}

// ---------------------------------------------------------------------------
// UI state <-> engine job
// ---------------------------------------------------------------------------

function buildFilter(filter: UiFilter): JobFilter {
  const value = filter.value.trim();
  switch (filter.field) {
    case "extension":
      return {
        type: "extension",
        value: value
          .split(",")
          .map((v) => v.trim())
          .filter(Boolean),
      };
    case "size":
      return { type: filter.operator === "<" ? "size_lt" : "size_gt", value };
    case "date":
      return { type: filter.operator === "before" ? "date_lt" : "date_gt", value };
    case "file_type":
      return { type: "file_type", value: value || "files" };
    default:
      return {
        type:
          filter.operator === "regex"
            ? "name_regex"
            : filter.operator === "equals"
              ? "name_equals"
              : "name_contains",
        value: filter.value,
      };
  }
}

function buildAction(action: UiAction): JobAction {
  if (action.type !== "rename") {
    return action.type === "delete"
      ? { type: "delete" }
      : { type: action.type, value: action.value ?? "" };
  }
  const renameMode = (action.renameMode ?? "replace") as JobAction["renameMode"];
  if (renameMode === "replace") {
    return { type: "rename", renameMode, find: action.find ?? "", replace: action.replace ?? "" };
  }
  if (renameMode === "number_sequential") {
    return {
      type: "rename",
      renameMode,
      value: action.value || "1",
      padding: action.padding || undefined,
      prefix: action.prefix || undefined,
      suffix: action.suffix || undefined,
    };
  }
  return { type: "rename", renameMode: "template", value: action.value ?? "" };
}

export function buildJob(path: string, filters: UiFilter[], actions: UiAction[]): Job {
  return { path, filters: filters.map(buildFilter), actions: actions.map(buildAction) };
}

export function getErrorMessage(error: unknown, fallback = "Something went wrong."): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message) return error.message;
  return fallback;
}

// ---------------------------------------------------------------------------
// Platform wording
// ---------------------------------------------------------------------------

const isWindows = typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);

/** "Recycle Bin" on Windows, "Trash" elsewhere. */
export const TRASH_NAME = isWindows ? "Recycle Bin" : "Trash";
export const FOLDER_PLACEHOLDER = isWindows
  ? String.raw`C:\Users\you\Downloads`
  : "/home/you/Downloads";
export const BACKUP_PLACEHOLDER = isWindows
  ? String.raw`./photos or D:\Backup`
  : "./photos or /mnt/backup";
