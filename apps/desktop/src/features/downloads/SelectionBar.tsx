import type { DownloadTask } from "@rdownloader/shared";
import { ChevronDown, Copy, Loader2, X } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { toIpcError } from "@/lib/ipc/commands";

import { ACTION_META } from "./action-meta";
import {
  BULK_ACTIONS,
  bulkTargets,
  linksOf,
  type BulkAction,
  type CopyKind,
  type DownloadAction,
} from "./model";

const BULK_LABEL: Partial<Record<BulkAction, string>> = {
  openPage: "Open source pages",
  moveTop: "Move to top",
  remove: "Remove",
};

interface SelectionBarProps {
  selected: readonly DownloadTask[];
  onAction: (action: DownloadAction, id: string) => Promise<void>;
  onClear: () => void;
}

/** Actions for every selected download at once. */
export function SelectionBar({ selected, onAction, onClear }: SelectionBarProps) {
  const [pending, setPending] = useState<BulkAction | null>(null);
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null);

  async function runAll(action: BulkAction) {
    const targets = bulkTargets(selected, action);
    setPending(action);
    setMessage(null);
    const errors: string[] = [];
    // One at a time, so pages open in list order and the queue isn't flooded.
    for (const task of targets) {
      try {
        await onAction(action, task.id);
      } catch (error) {
        errors.push(toIpcError(error).message);
      }
    }
    setPending(null);
    if (errors.length > 0) {
      const done = targets.length - errors.length;
      setMessage({
        text: `${String(done)} of ${String(targets.length)} done. ${errors[0] ?? ""}`,
        error: true,
      });
    } else if (action === "remove" || action === "cancel") {
      onClear();
    }
  }

  async function copy(kind: CopyKind) {
    const links = linksOf(selected, kind);
    try {
      await navigator.clipboard.writeText(links.join("\n"));
      const noun = kind === "url" ? "download link" : "source page link";
      setMessage({
        text: `Copied ${String(links.length)} ${noun}${links.length === 1 ? "" : "s"}.`,
        error: false,
      });
    } catch (error) {
      setMessage({ text: `Couldn’t copy: ${toIpcError(error).message}`, error: true });
    }
  }

  const pageLinks = linksOf(selected, "pageUrl").length;

  return (
    <div
      role="toolbar"
      aria-label="Selected downloads"
      className="sticky top-0 z-10 mx-8 mb-3 flex flex-wrap items-center gap-1 rounded-lg border bg-sidebar px-3 py-1.5 shadow-sm"
    >
      <span className="mr-2 text-sm font-medium tabular-nums">{selected.length} selected</span>
      {BULK_ACTIONS.map((action) => {
        const count = bulkTargets(selected, action).length;
        if (count === 0) return null;
        const { label, icon: Icon } = ACTION_META[action];
        return (
          <Button
            key={action}
            variant="ghost"
            size="sm"
            disabled={pending !== null}
            className={action === "remove" ? "text-destructive hover:text-destructive" : undefined}
            onClick={() => void runAll(action)}
          >
            {pending === action ? <Loader2 className="animate-spin" /> : <Icon />}
            {BULK_LABEL[action] ?? label}
            {count < selected.length ? (
              <span className="tabular-nums opacity-70">{count}</span>
            ) : null}
          </Button>
        );
      })}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="sm" disabled={pending !== null}>
            <Copy />
            Copy
            <ChevronDown />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start">
          <DropdownMenuItem disabled={pageLinks === 0} onSelect={() => void copy("pageUrl")}>
            <Copy /> Copy source page links
            <span className="ml-auto pl-3 text-xs text-muted-foreground tabular-nums">
              {pageLinks}
            </span>
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => void copy("url")}>
            <Copy /> Copy download links
            <span className="ml-auto pl-3 text-xs text-muted-foreground tabular-nums">
              {linksOf(selected, "url").length}
            </span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {message ? (
        <span
          role={message.error ? "alert" : "status"}
          className={message.error ? "text-xs text-destructive" : "text-xs text-muted-foreground"}
        >
          {message.text}
        </span>
      ) : null}
      <Button
        variant="ghost"
        size="sm"
        className="ml-auto"
        aria-label="Clear selection"
        title="Clear selection (Esc)"
        onClick={onClear}
      >
        <X />
        Clear
      </Button>
    </div>
  );
}
