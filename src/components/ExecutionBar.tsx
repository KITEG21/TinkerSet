import React, { ReactElement } from "react";
import { Play, RefreshCw } from "lucide-react";
import { useStore } from "../store/useStore";

interface ExecutionBarProps {
  onPreview: () => Promise<unknown>;
  onExecute: () => Promise<void>;
}

function Stat({ label, value, tone }: { label: string; value: number | string; tone?: string }) {
  return (
    <div className="rounded-2xl border border-[var(--border)] bg-[var(--panel-muted)] px-4 py-3">
      <div className="text-[11px] uppercase tracking-wide text-muted">{label}</div>
      <div className={`mt-1 text-xl font-semibold ${tone ?? ""}`}>{value}</div>
    </div>
  );
}

export default function ExecutionBar({ onPreview, onExecute }: ExecutionBarProps): ReactElement {
  const targetPath = useStore((s) => s.targetPath);
  const report = useStore((s) => s.report);
  const actions = useStore((s) => s.actions);
  const isLoading = useStore((s) => s.isLoading);

  const canExecute =
    Boolean(targetPath) && actions.length > 0 && (report?.matched ?? 0) > 0 && !isLoading;

  return (
    <section className="card space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide">Execution</h2>
          <p className="text-xs text-secondary">
            The preview updates live. Nothing changes on disk until you review and confirm.
          </p>
        </div>
        <div className="flex gap-2">
          <button
            onClick={() => onPreview()}
            disabled={!targetPath || isLoading}
            className="btn-secondary inline-flex items-center gap-2 rounded-2xl px-4 py-2 text-sm disabled:cursor-not-allowed disabled:opacity-50"
          >
            <RefreshCw size={16} className={isLoading ? "animate-spin" : ""} />
            Refresh
          </button>
          <button
            onClick={onExecute}
            disabled={!canExecute}
            className="btn-primary inline-flex items-center gap-2 rounded-2xl px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Play size={16} />
            Review &amp; apply
          </button>
        </div>
      </div>

      <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
        <Stat label="Matched" value={report?.matched ?? 0} tone="text-[var(--success)]" />
        <Stat label="Scanned" value={report?.total ?? 0} />
        <Stat label="Actions" value={actions.length} />
        <Stat
          label="Errors"
          value={report?.errors ?? 0}
          tone={(report?.errors ?? 0) > 0 ? "text-[var(--danger)]" : undefined}
        />
      </div>
    </section>
  );
}
