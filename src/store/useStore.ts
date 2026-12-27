import { create } from "zustand";
import type { Job, Report } from "../lib/tauriApi";

export interface Filter {
  id: string;
  /** name | extension | size | date | file_type */
  field: string;
  /** name: contains | equals | regex · size: > | < · date: before | after */
  operator: string;
  value: string;
}

export interface Action {
  id: string;
  type: string;
  renameMode?: string;
  find?: string;
  replace?: string;
  value?: string;
  padding?: number;
  prefix?: string;
  suffix?: string;
}

export interface DirectoryInfo {
  fileCount: number;
  folderCount: number;
  lastScannedAt: string | null;
}

export interface AppStore {
  targetPath: string;
  prompt: string;
  workspaceMode: "ui" | "ai";
  themeMode: "dark" | "light";
  filters: Filter[];
  actions: Action[];
  report: Report | null;
  previewMode: "matched" | "all";
  directoryInfo: DirectoryInfo;
  aiSuggestions: Job | null;
  settingsOpen: boolean;
  isLoading: boolean;
  error: string;
  status: string;

  setTargetPath: (p: string) => void;
  setPrompt: (prompt: string) => void;
  setWorkspaceMode: (mode: "ui" | "ai") => void;
  toggleThemeMode: () => void;
  setActions: (a: Action[]) => void;
  setReport: (r: Report | null) => void;
  setPreviewMode: (mode: "matched" | "all") => void;
  setDirectoryInfo: (info: DirectoryInfo) => void;
  setAiSuggestions: (job: Job | null) => void;
  setSettingsOpen: (open: boolean) => void;
  setLoading: (isLoading: boolean) => void;
  setError: (error: string) => void;
  setStatus: (status: string) => void;
  applyJob: (job: Job) => void;
  addFilter: () => void;
  updateFilter: (id: string, patch: Partial<Filter>) => void;
  removeFilter: (id: string) => void;
  addAction: () => void;
  updateAction: (id: string, patch: Partial<Action>) => void;
  removeAction: (id: string) => void;
}

const createId = (): string => `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;

const THEME_KEY = "tinkerset.theme";

function initialTheme(): "dark" | "light" {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // storage unavailable
  }
  return "dark";
}

const createEmptyFilter = (): Filter => ({
  id: createId(),
  field: "extension",
  operator: "equals",
  value: "txt",
});

const createEmptyAction = (): Action => ({
  id: createId(),
  type: "rename",
  renameMode: "replace",
  find: "",
  replace: "",
  value: "{name}",
  padding: 0,
  prefix: "",
  suffix: "",
});

/** Maps an engine filter (from the AI) back to the editable UI shape. */
function toUiFilter(filter: Job["filters"][number]): Filter {
  const value = Array.isArray(filter.value) ? filter.value.join(", ") : String(filter.value ?? "");
  const map: Record<string, [string, string]> = {
    extension: ["extension", "equals"],
    name_contains: ["name", "contains"],
    name_equals: ["name", "equals"],
    name_regex: ["name", "regex"],
    size_gt: ["size", ">"],
    size_lt: ["size", "<"],
    date_gt: ["date", "after"],
    date_lt: ["date", "before"],
    file_type: ["file_type", "equals"],
  };
  const [field, operator] = map[filter.type] ?? ["name", "contains"];
  return { id: createId(), field, operator, value };
}

function toUiAction(action: Job["actions"][number]): Action {
  return {
    id: createId(),
    type: action.type,
    renameMode: action.renameMode ?? (action.find ? "replace" : "template"),
    find: action.find ?? "",
    replace: action.replace ?? "",
    value: action.value ?? "",
    padding: action.padding ?? 0,
    prefix: action.prefix ?? "",
    suffix: action.suffix ?? "",
  };
}

export const useStore = create<AppStore>((set) => ({
  targetPath: "",
  prompt: "",
  workspaceMode: "ui",
  themeMode: initialTheme(),
  filters: [],
  actions: [createEmptyAction()],
  report: null,
  previewMode: "matched",
  directoryInfo: { fileCount: 0, folderCount: 0, lastScannedAt: null },
  aiSuggestions: null,
  settingsOpen: false,
  isLoading: false,
  error: "",
  status: "Ready",

  setTargetPath: (targetPath) => set({ targetPath }),
  setPrompt: (prompt) => set({ prompt }),
  setWorkspaceMode: (workspaceMode) => set({ workspaceMode }),
  toggleThemeMode: () =>
    set((state) => {
      const themeMode = state.themeMode === "dark" ? "light" : "dark";
      try {
        localStorage.setItem(THEME_KEY, themeMode);
      } catch {
        // storage unavailable
      }
      return { themeMode };
    }),
  setActions: (actions) => set({ actions }),
  setReport: (report) => set({ report }),
  setPreviewMode: (previewMode) => set({ previewMode }),
  setDirectoryInfo: (directoryInfo) => set({ directoryInfo }),
  setAiSuggestions: (aiSuggestions) => set({ aiSuggestions }),
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
  setLoading: (isLoading) => set({ isLoading }),
  setError: (error) => set({ error }),
  setStatus: (status) => set({ status }),

  applyJob: (job) =>
    set({
      filters: job.filters.map(toUiFilter),
      actions: job.actions.map(toUiAction),
      workspaceMode: "ui",
    }),

  addFilter: () => set((state) => ({ filters: [...state.filters, createEmptyFilter()] })),
  updateFilter: (id, patch) =>
    set((state) => ({
      filters: state.filters.map((filter) => (filter.id === id ? { ...filter, ...patch } : filter)),
    })),
  removeFilter: (id) => set((state) => ({ filters: state.filters.filter((f) => f.id !== id) })),

  addAction: () => set((state) => ({ actions: [...state.actions, createEmptyAction()] })),
  updateAction: (id, patch) =>
    set((state) => ({
      actions: state.actions.map((action) => (action.id === id ? { ...action, ...patch } : action)),
    })),
  removeAction: (id) => set((state) => ({ actions: state.actions.filter((a) => a.id !== id) })),
}));
