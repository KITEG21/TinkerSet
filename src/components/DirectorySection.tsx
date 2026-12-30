import React, { ReactElement } from "react";
import { FolderOpen, RefreshCw } from "lucide-react";
import { useStore } from "../store/useStore";
import { getErrorMessage, pickFolder, scanDirectory, FOLDER_PLACEHOLDER } from "../lib/tauriApi";

export default function DirectorySection(): ReactElement {
  const targetPath = useStore((s) => s.targetPath);
  const directoryInfo = useStore((s) => s.directoryInfo);
  const setTargetPath = useStore((s) => s.setTargetPath);
  const setDirectoryInfo = useStore((s) => s.setDirectoryInfo);
  const setError = useStore((s) => s.setError);

  const refreshInfo = async (path: string = targetPath): Promise<void> => {
    if (!path) return;
    try {
      const info = await scanDirectory(path);
      setDirectoryInfo({
        fileCount: info.file_count,
        folderCount: info.folder_count,
        lastScannedAt: new Date().toISOString(),
      });
    } catch (error) {
      setError(getErrorMessage(error, "Failed to scan the folder."));
    }
  };

  const handlePickFolder = async (): Promise<void> => {
    try {
      const path = await pickFolder("Select the folder to organize");
      if (!path) return;
      setError("");
      setTargetPath(path);
      await refreshInfo(path);
    } catch (error) {
      setError(getErrorMessage(error, "Failed to select a folder."));
    }
  };

  return (
    <section className="card space-y-4">
      <div className="flex items-center gap-2">
        <FolderOpen className="text-[var(--accent)]" />
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide">Folder</h2>
          <p className="text-xs text-secondary">
            Everything inside it, including subfolders, is scanned.
          </p>
        </div>
      </div>

      <div className="flex gap-2">
        <input
          value={targetPath}
          onChange={(event) => setTargetPath(event.target.value)}
          onBlur={() => refreshInfo()}
          placeholder={FOLDER_PLACEHOLDER}
          className="field input-focus mono min-w-0 flex-1 rounded-2xl px-3 py-2.5 text-sm placeholder:text-muted"
        />
        <button
          onClick={handlePickFolder}
          className="btn-primary inline-flex items-center gap-2 rounded-2xl px-4 text-sm font-medium"
        >
          <FolderOpen size={16} />
          Browse
        </button>
        <button
          onClick={() => refreshInfo()}
          disabled={!targetPath}
          aria-label="Rescan folder"
          title="Rescan folder"
          className="btn-secondary inline-flex items-center rounded-2xl px-3 disabled:opacity-50"
        >
          <RefreshCw size={16} />
        </button>
      </div>

      {directoryInfo.lastScannedAt ? (
        <p className="text-xs text-secondary">
          {directoryInfo.fileCount} files · {directoryInfo.folderCount} folders · scanned{" "}
          {new Date(directoryInfo.lastScannedAt).toLocaleTimeString()}
        </p>
      ) : null}
    </section>
  );
}
