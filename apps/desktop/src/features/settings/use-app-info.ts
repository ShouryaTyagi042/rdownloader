import type { AppInfo, IpcError } from "@rdownloader/shared";
import { useCallback, useEffect, useState } from "react";

import { getAppInfo, toIpcError } from "@/lib/ipc/commands";

export type AppInfoState =
  { status: "loading" } | { status: "ready"; info: AppInfo } | { status: "error"; error: IpcError };

/** Loads app facts from the backend, with an explicit state per outcome. */
export function useAppInfo(): AppInfoState & { reload: () => void } {
  const [state, setState] = useState<AppInfoState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let cancelled = false;
    getAppInfo().then(
      (info) => {
        if (!cancelled) setState({ status: "ready", info });
      },
      (error: unknown) => {
        if (!cancelled) setState({ status: "error", error: toIpcError(error) });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [attempt]);

  const reload = useCallback(() => {
    setState({ status: "loading" });
    setAttempt((n) => n + 1);
  }, []);

  return { ...state, reload };
}
