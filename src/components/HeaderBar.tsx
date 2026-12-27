import React, { ReactElement } from "react";
import { Bot, MoonStar, Settings2, SlidersHorizontal, Sun, Workflow } from "lucide-react";
import { useStore } from "../store/useStore";
import { startWindowDrag, toggleMaximize } from "../lib/tauriApi";
import WindowControls from "./WindowControls";

export default function HeaderBar(): ReactElement {
  const status = useStore((s) => s.status);
  const error = useStore((s) => s.error);
  const workspaceMode = useStore((s) => s.workspaceMode);
  const setWorkspaceMode = useStore((s) => s.setWorkspaceMode);
  const themeMode = useStore((s) => s.themeMode);
  const toggleThemeMode = useStore((s) => s.toggleThemeMode);
  const setSettingsOpen = useStore((s) => s.setSettingsOpen);

  const handleTitleBarMouseDown = (event: React.MouseEvent<HTMLDivElement>): void => {
    if (event.button !== 0 || event.detail > 1 || (event.target as HTMLElement).closest("button"))
      return;
    startWindowDrag().catch(() => undefined);
  };

  const modeButton = (mode: "ui" | "ai", label: string, Icon: typeof Bot) => (
    <button
      onClick={() => setWorkspaceMode(mode)}
      className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-sm ${
        workspaceMode === mode ? "bg-[var(--primary)] text-[var(--on-primary)]" : "text-secondary"
      }`}
    >
      <Icon size={15} />
      {label}
    </button>
  );

  return (
    <header className="surface rounded-3xl px-5 py-4">
      <div className="flex flex-col gap-4">
        <div className="flex items-start justify-between gap-4">
          <div
            className="flex min-w-0 flex-1 cursor-default select-none items-center gap-3"
            onMouseDown={handleTitleBarMouseDown}
            onDoubleClick={() => toggleMaximize().catch(() => undefined)}
          >
            <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[var(--panel-muted)] text-[var(--accent)] ring-1 ring-[var(--border)]">
              <Workflow size={22} />
            </div>
            <div className="min-w-0">
              <h1 className="text-xl font-semibold tracking-tight md:text-2xl">TinkerSet</h1>
              <p className="text-sm text-secondary">Filter, preview and organize files in bulk.</p>
            </div>
          </div>
          <WindowControls />
        </div>

        <div className="flex flex-wrap items-center gap-2 text-sm">
          <div className="inline-flex rounded-full border border-[var(--border)] bg-[var(--panel-muted)] p-0.5">
            {modeButton("ui", "Editor", SlidersHorizontal)}
            {modeButton("ai", "AI assistant", Bot)}
          </div>
          <span className="chip rounded-full px-3 py-1 text-sm">{status}</span>
          <div className="ml-auto flex gap-2">
            <button
              onClick={() => setSettingsOpen(true)}
              className="btn-ghost inline-flex items-center gap-2 rounded-full px-3 py-1.5 text-sm"
            >
              <Settings2 size={15} />
              AI settings
            </button>
            <button
              onClick={toggleThemeMode}
              aria-label="Toggle theme"
              title="Toggle theme"
              className="btn-ghost inline-flex items-center rounded-full px-3 py-1.5 text-sm"
            >
              {themeMode === "dark" ? <Sun size={15} /> : <MoonStar size={15} />}
            </button>
          </div>
        </div>

        {error ? (
          <div className="animate-slide-down rounded-2xl border border-[var(--danger)]/30 bg-[var(--panel-muted)] px-4 py-2.5 text-sm text-[var(--danger)]">
            {error}
          </div>
        ) : null}
      </div>
    </header>
  );
}
