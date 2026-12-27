import React, { ReactElement, useEffect, useState } from "react";
import { KeyRound, Loader } from "lucide-react";
import { useStore } from "../store/useStore";
import {
  getErrorMessage,
  getSettings,
  saveSettings,
  type AiSettings,
  type ProviderId,
} from "../lib/tauriApi";

const PROVIDERS: {
  id: ProviderId;
  label: string;
  hint: string;
  model: string;
  baseUrl: string;
  key: boolean;
}[] = [
  {
    id: "offline",
    label: "Offline rules",
    hint: "No AI, no network. Understands common English and Spanish requests.",
    model: "",
    baseUrl: "",
    key: false,
  },
  {
    id: "groq",
    label: "Groq",
    hint: "Fast and has a free tier. Get a key at console.groq.com.",
    model: "llama-3.3-70b-versatile",
    baseUrl: "https://api.groq.com/openai/v1",
    key: true,
  },
  {
    id: "openai",
    label: "OpenAI",
    hint: "Get a key at platform.openai.com.",
    model: "gpt-4o-mini",
    baseUrl: "https://api.openai.com/v1",
    key: true,
  },
  {
    id: "ollama",
    label: "Ollama (local)",
    hint: "Runs on your machine. Install Ollama and pull a model first.",
    model: "llama3.2",
    baseUrl: "http://127.0.0.1:11434/v1",
    key: false,
  },
  {
    id: "custom",
    label: "Custom",
    hint: "Any OpenAI-compatible chat completions API.",
    model: "",
    baseUrl: "",
    key: false,
  },
];

const DEFAULTS: AiSettings = {
  provider: "offline",
  apiKey: "",
  model: "",
  baseUrl: "",
  shareFileNames: true,
};

export default function SettingsModal(): ReactElement {
  const setOpen = useStore((s) => s.setSettingsOpen);
  const setStatus = useStore((s) => s.setStatus);
  const [settings, setSettings] = useState<AiSettings>(DEFAULTS);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    getSettings()
      .then((s) => setSettings({ ...DEFAULTS, ...s }))
      .catch((e) => setError(getErrorMessage(e)));
    const handleKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [setOpen]);

  const provider = PROVIDERS.find((p) => p.id === settings.provider) ?? PROVIDERS[0];
  const update = (patch: Partial<AiSettings>) => setSettings((s) => ({ ...s, ...patch }));

  const handleSave = async () => {
    try {
      setLoading(true);
      await saveSettings(settings);
      setStatus(`AI provider: ${provider.label}`);
      setOpen(false);
    } catch (e) {
      setError(getErrorMessage(e, "Could not save settings."));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <div
        className="animate-fade-in absolute inset-0 bg-black/50"
        onClick={() => setOpen(false)}
      />
      <div
        role="dialog"
        aria-modal="true"
        className="animate-scale-in card relative w-[min(560px,100%)] space-y-4"
      >
        <div className="flex items-center gap-2">
          <KeyRound className="text-[var(--accent)]" />
          <div>
            <h3 className="text-lg font-semibold">AI provider</h3>
            <p className="text-xs text-secondary">
              Used by the AI assistant to turn requests into workflows.
            </p>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
          {PROVIDERS.map((p) => (
            <button
              key={p.id}
              onClick={() => update({ provider: p.id })}
              className={`rounded-xl border px-3 py-2 text-left text-sm ${
                p.id === settings.provider
                  ? "border-[var(--primary)] bg-[var(--panel-muted)]"
                  : "border-[var(--border)] hover:bg-[var(--panel-muted)]"
              }`}
            >
              {p.label}
            </button>
          ))}
        </div>
        <p className="text-xs text-secondary">{provider.hint}</p>

        {provider.id !== "offline" ? (
          <div className="space-y-3">
            {provider.key || provider.id === "custom" ? (
              <label className="block">
                <span className="mb-1 block text-[11px] uppercase tracking-wide text-muted">
                  API key {provider.key ? "" : "(optional)"}
                </span>
                <input
                  type="password"
                  value={settings.apiKey}
                  onChange={(e) => update({ apiKey: e.target.value })}
                  placeholder="sk-..."
                  autoComplete="off"
                  className="field input-focus mono w-full rounded-xl px-3 py-2 text-sm"
                />
              </label>
            ) : null}
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="block">
                <span className="mb-1 block text-[11px] uppercase tracking-wide text-muted">
                  Model
                </span>
                <input
                  value={settings.model}
                  onChange={(e) => update({ model: e.target.value })}
                  placeholder={provider.model || "model name"}
                  className="field input-focus mono w-full rounded-xl px-3 py-2 text-sm"
                />
              </label>
              <label className="block">
                <span className="mb-1 block text-[11px] uppercase tracking-wide text-muted">
                  Base URL
                </span>
                <input
                  value={settings.baseUrl}
                  onChange={(e) => update({ baseUrl: e.target.value })}
                  placeholder={provider.baseUrl || "https://.../v1"}
                  className="field input-focus mono w-full rounded-xl px-3 py-2 text-sm"
                />
              </label>
            </div>
            <label className="flex items-start gap-2 text-sm text-secondary">
              <input
                type="checkbox"
                checked={settings.shareFileNames}
                onChange={(e) => update({ shareFileNames: e.target.checked })}
                className="mt-1"
              />
              Send up to 40 file names from the folder with the request, so the model can infer
              naming patterns.
            </label>
            <p className="text-[11px] text-muted">
              Settings are stored locally in your user profile. If the provider fails, the offline
              rules are used.
            </p>
          </div>
        ) : null}

        {error ? <p className="text-sm text-[var(--danger)]">{error}</p> : null}

        <div className="flex justify-end gap-2">
          <button
            onClick={() => setOpen(false)}
            className="btn-ghost rounded-2xl px-4 py-2 text-sm"
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={loading}
            className="btn-primary inline-flex items-center gap-2 rounded-2xl px-4 py-2 text-sm font-medium"
          >
            {loading ? <Loader size={14} className="animate-spin" /> : null}
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
