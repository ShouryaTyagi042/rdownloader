import { useEffect } from "react";

import { CaptureScreen } from "@/features/capture/CaptureScreen";
import { DownloadsScreen } from "@/features/downloads/DownloadsScreen";
import { HistoryScreen } from "@/features/history/HistoryScreen";
import { LibraryScreen } from "@/features/library/LibraryScreen";
import { SettingsScreen } from "@/features/settings/SettingsScreen";
import { useCaptureStore } from "@/stores/capture-store";
import { useDownloadsStore } from "@/stores/downloads-store";
import { useNavigationStore } from "@/stores/navigation-store";

import type { ViewId } from "./navigation";
import { Sidebar } from "./Sidebar";
import { useViewShortcuts } from "./use-view-shortcuts";

const SCREENS: Record<ViewId, () => React.JSX.Element> = {
  downloads: DownloadsScreen,
  capture: CaptureScreen,
  library: LibraryScreen,
  history: HistoryScreen,
  settings: SettingsScreen,
};

export function App() {
  useViewShortcuts();
  const initDownloads = useDownloadsStore((s) => s.init);
  const initCapture = useCaptureStore((s) => s.init);
  useEffect(() => {
    void initDownloads();
    void initCapture();
  }, [initDownloads, initCapture]);
  const view = useNavigationStore((state) => state.view);
  const Screen = SCREENS[view];

  return (
    <div className="flex h-full">
      <Sidebar />
      <main className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <Screen />
      </main>
    </div>
  );
}
