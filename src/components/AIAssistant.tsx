import React, { ReactElement, useState } from "react";
import { CheckCircle2, Info, Loader, Settings2, Wand2 } from "lucide-react";
import { useStore } from "../store/useStore";
import {
  getErrorMessage,
  interpretPrompt,
  type Interpretation,
  type JobAction,
  type JobFilter,
  TRASH_NAME,
} from "../lib/tauriApi";

const EXAMPLES = [
  "Move all .jpg and .png files to ./photos",
  "Copy videos larger than 100 MB to ./backup",
  'Replace "One Piece" with "OP" in the names',
  "Numera las carpetas con 2 dígitos",
  "Delete .tmp files older than 2024-01-01",
];

function describeFilter(filter: JobFilter): string {
  const value = Array.isArray(filter.value) ? filter.value.join(", ") : filter.value;
  return `${filter.type.replace("_", " ")}: ${value}`;
}

function describeAction(action: JobAction): string {
  if (action.type === "rename") {
    if (action.renameMode === "replace") return `rename: "${action.find}" → "${action.replace}"`;
    if (action.renameMode === "number_sequential") {
      return `rename: number from ${action.value}${action.padding ? `, ${action.padding} digits` : ""}`;
    }
    return `rename: ${action.value}`;
  }
  return action.type === "delete"
    ? `delete (${TRASH_NAME.toLowerCase()})`
    : `${action.type} → ${action.value}`;
}

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;

export default function AIAssistant(): ReactElement {
  const targetPath = useStore((s) => s.targetPath);
  const prompt = useStore((s) => s.prompt);
  const setPrompt = useStore((s) => s.setPrompt);
  const applyJob = useStore((s) => s.applyJob);
  const setError = useStore((s) => s.setError);
  const setStatus = useStore((s) => s.setStatus);
  const setSettingsOpen = useStore((s) => s.setSettingsOpen);
  const [result, setResult] = useState<Interpretation | null>(null);
  const [busy, setBusy] = useState(false);

  const handleGenerate = async (): Promise<void> => {
    if (!targetPath) {
      setError("Pick a folder first.");
      return;
    }
    try {
      setBusy(true);
      setError("");
      setStatus("Interpreting request...");
      const interpretation = await interpretPrompt(prompt, targetPath);
      setResult(interpretation);
      setStatus("Suggestion ready");
    } catch (error) {
      setResult(null);
      setError(getErrorMessage(error, "Failed to interpret the request."));
      setStatus("Ready");
    } finally {
      setBusy(false);
    }
  };

  const handleApply = (): void => {
    if (!result) return;
    applyJob(result.job);
    setStatus("Suggestion loaded into the editor");
  };

  return (
    <section className="card space-y-4">
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2">
          <Wand2 className="text-[var(--accent)]" />
          <div>
            <h2 className="text-sm font-semibold uppercase tracking-wide">AI assistant</h2>
            <p className="text-xs text-secondary">
              Describe the task. It only fills the editor, it never executes.
            </p>
          </div>
        </div>
        <button
          onClick={() => setSettingsOpen(true)}
          className="btn-ghost inline-flex items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs"
        >
          <Settings2 size={14} />
          Provider
        </button>
      </div>

      <textarea
        value={prompt}
        onChange={(event) => setPrompt(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) handleGenerate();
        }}
        placeholder="e.g. move the PDFs bigger than 5 MB to ./documents"
        className="field input-focus min-h-28 w-full resize-none rounded-2xl px-3 py-2 text-sm placeholder:text-muted"
      />

      <div className="flex flex-wrap gap-1.5">
        {EXAMPLES.map((example) => (
          <button
            key={example}
            onClick={() => setPrompt(example)}
            className="chip rounded-full px-2.5 py-1 text-[11px]"
          >
            {example}
          </button>
        ))}
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          onClick={handleGenerate}
          disabled={busy || !prompt.trim()}
          data-loading={busy ? "true" : "false"}
          className="btn-primary inline-flex items-center gap-2 rounded-2xl px-4 py-2 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-60"
        >
          {busy ? <Loader size={16} className="animate-spin" /> : <Wand2 size={16} />}
          {busy ? "Thinking..." : "Generate"}
        </button>
        <button
          onClick={handleApply}
          disabled={!result}
          className="btn-secondary inline-flex items-center gap-2 rounded-2xl px-4 py-2 text-sm disabled:cursor-not-allowed disabled:opacity-50"
        >
          <CheckCircle2 size={16} />
          Load into editor
        </button>
      </div>

      {result ? (
        <div className="animate-fade-in space-y-2 rounded-2xl border border-[var(--border)] bg-[var(--panel-muted)] p-3 text-xs">
          <div className="flex items-center gap-2">
            <span className={`badge ${result.source === "ai" ? "badge-success" : "badge-muted"}`}>
              {result.source === "ai" ? "AI model" : "Offline rules"}
            </span>
            <span className="text-muted">
              {plural(result.job.filters.length, "filter")} ·{" "}
              {plural(result.job.actions.length, "action")}
            </span>
          </div>
          {result.notice ? (
            <p className="flex gap-1.5 text-[var(--warning)]">
              <Info size={14} className="mt-0.5 shrink-0" />
              {result.notice}
            </p>
          ) : null}
          <ul className="mono space-y-1 text-secondary">
            {result.job.filters.map((f, i) => (
              <li key={`f${i}`}>• {describeFilter(f)}</li>
            ))}
            {result.job.actions.map((a, i) => (
              <li key={`a${i}`}>
                {i + 1}. {describeAction(a)}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}
