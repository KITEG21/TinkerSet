import React, { ReactElement } from "react";
import { ArrowRight, Copy, File, Filter, Folder, Trash2 } from "lucide-react";
import { useStore } from "../store/useStore";
import { TRASH_NAME, type Entry } from "../lib/tauriApi";

const MAX_ROWS = 500;

const badgeClass: Record<Entry["status"], string> = {
  matched: "badge-success",
  done: "badge-success",
  ignored: "badge-muted",
  error: "badge-error",
};

function EntryRow({ entry }: { entry: Entry }): ReactElement {
  const changed = entry.result && entry.result !== entry.original;
  const Icon = entry.is_dir ? Folder : File;

  return (
    <div className="rounded-xl border border-[var(--border)] bg-[var(--panel-muted)] px-3 py-2 text-xs">
      <div className="flex flex-wrap items-center gap-2">
        <span className={`badge ${badgeClass[entry.status]}`}>{entry.status}</span>
        <Icon size={14} className="shrink-0 text-muted" />
        <code className="mono min-w-0 flex-1 truncate text-secondary" title={entry.original}>
          {entry.original}
        </code>
        {entry.deleted ? (
          <span className="inline-flex items-center gap-1 text-[var(--danger)]">
            <Trash2 size={13} /> {TRASH_NAME}
          </span>
        ) : changed ? (
          <>
            <ArrowRight size={13} className="shrink-0 text-muted" />
            <code className="mono min-w-0 flex-1 truncate" title={entry.result}>
              {entry.result}
            </code>
          </>
        ) : null}
      </div>
      {entry.copies?.map((copy) => (
        <div key={copy} className="mt-1 flex items-center gap-1 pl-1 text-[11px] text-muted">
          <Copy size={12} /> copy → <code className="mono truncate">{copy}</code>
        </div>
      ))}
      {entry.error ? (
        <div className="mt-1 text-[11px] text-[var(--danger)]">{entry.error}</div>
      ) : null}
    </div>
  );
}

export default function PreviewSection({ embedded = false }: { embedded?: boolean }): ReactElement {
  const report = useStore((s) => s.report);
  const targetPath = useStore((s) => s.targetPath);
  const previewMode = useStore((s) => s.previewMode);
  const setPreviewMode = useStore((s) => s.setPreviewMode);

  const entries = (report?.entries ?? []).filter(
    (entry) => previewMode === "all" || entry.status !== "ignored"
  );
  const visible = entries.slice(0, MAX_ROWS);

  const emptyMessage = !targetPath
    ? "Pick a folder to start."
    : report
      ? "No items match the current filters."
      : "Building preview...";

  return (
    <section className={embedded ? "space-y-3" : "card space-y-4"}>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide">Preview</h2>
          <p className="text-xs text-secondary">
            Before and after for every item, including conflicts.
          </p>
        </div>
        <button
          onClick={() => setPreviewMode(previewMode === "matched" ? "all" : "matched")}
          className="btn-ghost inline-flex items-center gap-2 rounded-2xl px-3 py-1.5 text-xs"
        >
          <Filter size={14} />
          {previewMode === "matched" ? "Show all items" : "Matched only"}
        </button>
      </div>

      <div
        className={`space-y-2 overflow-y-auto pr-1 ${embedded ? "max-h-[55vh]" : "max-h-[60vh]"}`}
      >
        {visible.length > 0 ? (
          visible.map((entry) => <EntryRow key={entry.original} entry={entry} />)
        ) : (
          <div className="rounded-2xl border border-dashed border-[var(--border)] bg-[var(--panel-muted)] px-4 py-10 text-center text-sm text-secondary">
            {emptyMessage}
          </div>
        )}
        {entries.length > MAX_ROWS ? (
          <p className="text-center text-xs text-muted">
            Showing the first {MAX_ROWS} of {entries.length} items.
          </p>
        ) : null}
      </div>
    </section>
  );
}
