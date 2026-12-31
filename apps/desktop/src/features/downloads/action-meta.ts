import {
  ArrowDownToLine,
  ArrowUpToLine,
  ExternalLink,
  FolderSearch,
  Globe,
  Pause,
  Play,
  RotateCw,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react";

import type { DownloadAction } from "./model";

export const ACTION_META: Record<DownloadAction, { label: string; icon: LucideIcon }> = {
  pause: { label: "Pause", icon: Pause },
  resume: { label: "Resume", icon: Play },
  cancel: { label: "Cancel", icon: X },
  retry: { label: "Retry", icon: RotateCw },
  open: { label: "Open", icon: ExternalLink },
  reveal: { label: "Show in Finder", icon: FolderSearch },
  openPage: { label: "Open source page", icon: Globe },
  moveTop: { label: "Move to top of queue", icon: ArrowUpToLine },
  moveBottom: { label: "Move to bottom of queue", icon: ArrowDownToLine },
  remove: { label: "Remove from list", icon: Trash2 },
};
