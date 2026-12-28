import { Download, History, LibraryBig, Radar, Settings, type LucideIcon } from "lucide-react";

export interface ViewDefinition {
  readonly id: ViewId;
  readonly label: string;
  readonly icon: LucideIcon;
  /** Digit pressed with ⌘ (macOS) or Ctrl to jump to this view. */
  readonly shortcut: string;
}

export type ViewId = "downloads" | "capture" | "library" | "history" | "settings";

export const VIEWS: readonly ViewDefinition[] = [
  { id: "downloads", label: "Downloads", icon: Download, shortcut: "1" },
  { id: "capture", label: "Media Capture", icon: Radar, shortcut: "2" },
  { id: "library", label: "Library", icon: LibraryBig, shortcut: "3" },
  { id: "history", label: "History", icon: History, shortcut: "4" },
  { id: "settings", label: "Settings", icon: Settings, shortcut: "5" },
];

export const DEFAULT_VIEW: ViewId = "downloads";

/**
 * Roving-focus movement for a vertical list: arrows wrap around, Home/End
 * jump to the ends. Returns `undefined` for keys the list doesn't handle.
 */
export function nextFocusIndex(key: string, current: number, count: number): number | undefined {
  const last = count - 1;
  switch (key) {
    case "ArrowDown":
      return current >= last ? 0 : current + 1;
    case "ArrowUp":
      return current <= 0 ? last : current - 1;
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return undefined;
  }
}

/** Resolves a ⌘/Ctrl + digit shortcut to a view, if one matches. */
export function viewForShortcut(key: string): ViewId | undefined {
  return VIEWS.find((view) => view.shortcut === key)?.id;
}
