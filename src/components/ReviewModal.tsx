import React, { useEffect, ReactElement } from "react";
import { AlertTriangle } from "lucide-react";
import PreviewSection from "./PreviewSection";
import { useStore } from "../store/useStore";
import { TRASH_NAME } from "../lib/tauriApi";

interface ReviewModalProps {
  onClose: () => void;
  onConfirm: () => void;
}

export default function ReviewModal({ onClose, onConfirm }: ReviewModalProps): ReactElement {
  const report = useStore((s) => s.report);
  const matched = report?.matched ?? 0;
  const deletions = report?.entries.filter((e) => e.deleted).length ?? 0;

  useEffect(() => {
    const handleKey = (e: KeyboardEvent): void => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onClose]);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <div className="animate-fade-in absolute inset-0 bg-black/50" onClick={onClose} />

      <div
        role="dialog"
        aria-modal="true"
        className="animate-scale-in card relative flex max-h-[90vh] w-[min(1000px,100%)] flex-col gap-4"
      >
        <div>
          <h3 className="text-lg font-semibold">Review changes</h3>
          <p className="text-sm text-secondary">
            {matched} item{matched === 1 ? "" : "s"} will be changed. Existing files are never
            overwritten.
          </p>
        </div>

        {deletions > 0 ? (
          <div className="flex items-center gap-2 rounded-2xl border border-[var(--warning)]/30 bg-[var(--panel-muted)] px-3 py-2 text-sm text-[var(--warning)]">
            <AlertTriangle size={16} />
            {deletions} item{deletions === 1 ? "" : "s"} will be moved to the {TRASH_NAME}.
          </div>
        ) : null}

        <div className="min-h-0 flex-1 overflow-hidden">
          <PreviewSection embedded />
        </div>

        <div className="flex justify-end gap-2">
          <button onClick={onClose} className="btn-ghost rounded-2xl px-4 py-2 text-sm">
            Cancel
          </button>
          <button
            onClick={onConfirm}
            className="btn-primary rounded-2xl px-4 py-2 text-sm font-medium"
          >
            Confirm and apply
          </button>
        </div>
      </div>
    </div>
  );
}
