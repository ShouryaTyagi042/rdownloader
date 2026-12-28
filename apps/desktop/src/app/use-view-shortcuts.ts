import { useEffect } from "react";

import { useNavigationStore } from "@/stores/navigation-store";

import { viewForShortcut } from "./navigation";

/** Registers ⌘1–⌘5 (Ctrl on Windows/Linux) to switch views. */
export function useViewShortcuts(): void {
  const setView = useNavigationStore((state) => state.setView);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return;
      const view = viewForShortcut(event.key);
      if (!view) return;
      event.preventDefault();
      setView(view);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [setView]);
}
