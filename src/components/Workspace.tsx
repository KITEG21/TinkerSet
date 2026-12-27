import React, { useCallback, useEffect, useMemo, useRef, useState, ReactElement } from "react";
import ReviewModal from "./ReviewModal";
import FiltersSection from "./FiltersSection";
import ActionsSection from "./ActionsSection";
import ExecutionBar from "./ExecutionBar";
import PreviewSection from "./PreviewSection";
import AIAssistant from "./AIAssistant";
import DirectorySection from "./DirectorySection";
import { useStore } from "../store/useStore";
import { buildJob, executeJob, getErrorMessage, previewJob, scanDirectory } from "../lib/tauriApi";

export default function Workspace(): ReactElement {
  const targetPath = useStore((s) => s.targetPath);
  const workspaceMode = useStore((s) => s.workspaceMode);
  const filters = useStore((s) => s.filters);
  const actions = useStore((s) => s.actions);
  const setReport = useStore((s) => s.setReport);
  const setLoading = useStore((s) => s.setLoading);
  const setError = useStore((s) => s.setError);
  const setStatus = useStore((s) => s.setStatus);
  const setDirectoryInfo = useStore((s) => s.setDirectoryInfo);
  const [reviewVisible, setReviewVisible] = useState(false);
  const requestId = useRef(0);

  const job = useMemo(() => buildJob(targetPath, filters, actions), [targetPath, filters, actions]);

  const refreshPreview = useCallback(async (): Promise<boolean> => {
    if (!targetPath) return false;
    const id = ++requestId.current;
    try {
      setLoading(true);
      const report = await previewJob(job);
      if (id !== requestId.current) return false;
      setReport(report);
      setError("");
      setStatus(`${report.matched} of ${report.total} items match`);
      return true;
    } catch (error) {
      if (id !== requestId.current) return false;
      setReport(null);
      setError(getErrorMessage(error, "Failed to build preview."));
      setStatus("Fix the highlighted problem");
      return false;
    } finally {
      if (id === requestId.current) setLoading(false);
    }
  }, [job, targetPath, setError, setLoading, setReport, setStatus]);

  // Live preview: re-run shortly after any change to the folder, filters or actions.
  useEffect(() => {
    if (!targetPath) return;
    const timeoutId = window.setTimeout(refreshPreview, 350);
    return () => window.clearTimeout(timeoutId);
  }, [targetPath, refreshPreview]);

  const handleExecute = useCallback(async () => {
    if (await refreshPreview()) setReviewVisible(true);
  }, [refreshPreview]);

  const confirmExecute = useCallback(async () => {
    setReviewVisible(false);
    requestId.current++;
    try {
      setLoading(true);
      setError("");
      setStatus("Applying changes...");
      const report = await executeJob(job);
      setReport(report);
      setStatus(
        report.errors > 0
          ? `Applied with ${report.errors} error${report.errors === 1 ? "" : "s"}`
          : `Done: ${report.matched} item${report.matched === 1 ? "" : "s"} processed`
      );
      const info = await scanDirectory(targetPath);
      setDirectoryInfo({
        fileCount: info.file_count,
        folderCount: info.folder_count,
        lastScannedAt: new Date().toISOString(),
      });
    } catch (error) {
      setError(getErrorMessage(error, "Failed to apply changes."));
      setStatus("Ready");
    } finally {
      setLoading(false);
    }
  }, [job, targetPath, setDirectoryInfo, setError, setLoading, setReport, setStatus]);

  return (
    <main className="grid flex-1 gap-4 xl:grid-cols-12">
      <div className="space-y-4 xl:col-span-5">
        {workspaceMode === "ui" ? (
          <>
            <DirectorySection />
            <FiltersSection />
            <ActionsSection />
          </>
        ) : (
          <>
            <DirectorySection />
            <AIAssistant />
          </>
        )}
      </div>

      <div className="space-y-4 xl:col-span-7">
        <ExecutionBar onPreview={refreshPreview} onExecute={handleExecute} />
        <PreviewSection />
      </div>

      {reviewVisible ? (
        <ReviewModal onClose={() => setReviewVisible(false)} onConfirm={confirmExecute} />
      ) : null}
    </main>
  );
}
