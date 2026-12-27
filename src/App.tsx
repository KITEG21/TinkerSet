import React, { useEffect } from "react";
import HeaderBar from "./components/HeaderBar";
import Workspace from "./components/Workspace";
import SettingsModal from "./components/SettingsModal";
import { useStore } from "./store/useStore";

export default function App(): React.ReactElement {
  const themeMode = useStore((s) => s.themeMode);
  const settingsOpen = useStore((s) => s.settingsOpen);

  useEffect(() => {
    document.documentElement.classList.toggle("theme-dark", themeMode === "dark");
  }, [themeMode]);

  return (
    <div className="app-shell min-h-screen">
      <div className="mx-auto flex min-h-screen w-full max-w-7xl flex-col gap-4 p-4 md:p-5">
        <HeaderBar />
        <Workspace />
      </div>
      {settingsOpen ? <SettingsModal /> : null}
    </div>
  );
}
