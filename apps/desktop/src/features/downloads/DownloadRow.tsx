import type { DownloadTask } from "@rdownloader/shared";
import {
  AlertCircle,
  ArrowDownToLine,
  CheckCircle2,
  Copy,
  Loader2,
  MoreHorizontal,
  Pause,
  X,
} from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Progress } from "@/components/ui/progress";
import {
  estimateSeconds,
  formatBytes,
  formatDuration,
  formatSpeed,
  progressRatio,
} from "@/lib/format";
import { toIpcError } from "@/lib/ipc/commands";
import { cn } from "@/lib/utils";

import { ACTION_META } from "./action-meta";
import { displayName, menuActions, primaryActions, type DownloadAction } from "./model";

const STATUS_LABEL: Record<DownloadTask["status"], string> = {
  queued: "Queued",
  extracting: "Extracting",
  downloading: "Downloading",
  processing: "Processing",
  completed: "Completed",
  paused: "Paused",
  failed: "Failed",
  cancelled: "Cancelled",
};

function sizeText(task: DownloadTask): string {
  if (task.totalBytes === null) {
    return task.downloadedBytes > 0 ? formatBytes(task.downloadedBytes) : "Size unknown";
  }
  if (task.status === "completed") return formatBytes(task.totalBytes);
  return `${formatBytes(task.downloadedBytes)} of ${formatBytes(task.totalBytes)}`;
}

function details(task: DownloadTask): string[] {
  const parts = [STATUS_LABEL[task.status], sizeText(task)];
  if (task.status === "downloading") {
    parts.push(formatSpeed(task.speedBps));
    const eta = estimateSeconds(task.downloadedBytes, task.totalBytes, task.speedBps);
    if (eta !== undefined) parts.push(`${formatDuration(eta)} left`);
    if (task.connections > 1) parts.push(`${String(task.connections)} connections`);
  }
  return parts;
}

interface DownloadRowProps {
  task: DownloadTask;
  onAction: (action: DownloadAction, id: string) => Promise<void>;
  selected?: boolean;
  /** `range` is true when Shift is held, to select everything since the last click. */
  onToggleSelect?: (id: string, range: boolean) => void;
}

export function DownloadRow({
  task,
  onAction,
  selected = false,
  onToggleSelect,
}: DownloadRowProps) {
  const [pending, setPending] = useState<DownloadAction | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const name = displayName(task);
  const ratio =
    task.status === "completed" ? 1 : progressRatio(task.downloadedBytes, task.totalBytes);
  const showBar = task.status !== "completed" && task.status !== "cancelled";
  const menu = menuActions(task);

  async function run(action: DownloadAction) {
    setPending(action);
    setActionError(null);
    try {
      await onAction(action, task.id);
    } catch (error) {
      setActionError(toIpcError(error).message);
    } finally {
      setPending(null);
    }
  }

  return (
    <li
      className={cn(
        "group flex items-center gap-4 px-8 py-3 transition-colors hover:bg-accent/30",
        selected && "bg-accent/40 hover:bg-accent/50",
      )}
    >
      {onToggleSelect ? (
        <Checkbox
          aria-label={`Select ${name}`}
          checked={selected}
          onClick={(e) => {
            onToggleSelect(task.id, e.shiftKey);
          }}
          onChange={() => {
            // Handled in onClick, which knows whether Shift was held.
          }}
        />
      ) : null}
      <StatusIcon task={task} />
      <div className="min-w-0 flex-1 space-y-1.5">
        <div className="flex items-baseline justify-between gap-4">
          <p className="truncate text-sm font-medium" title={task.url}>
            {name}
          </p>
          {task.status === "downloading" && ratio !== undefined ? (
            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
              {Math.round(ratio * 100)}%
            </span>
          ) : null}
        </div>
        {showBar ? (
          <Progress
            value={task.status === "queued" ? 0 : ratio}
            label={`${name} progress`}
            tone={
              task.status === "failed" ? "error" : task.status === "paused" ? "muted" : "default"
            }
          />
        ) : null}
        <p className="text-xs text-muted-foreground tabular-nums">{details(task).join(" · ")}</p>
        {task.status === "failed" ? (
          <p className="selectable text-xs text-destructive">{task.error.message}</p>
        ) : null}
        {task.status === "failed" && task.pageUrl ? (
          <p className="text-xs text-muted-foreground">
            If the link has expired,{" "}
            <button
              type="button"
              className="text-primary underline-offset-2 hover:underline"
              title={task.pageUrl}
              disabled={pending !== null}
              onClick={() => void run("openPage")}
            >
              open the source page
            </button>{" "}
            and download it again.
          </p>
        ) : null}
        {task.status === "failed" && task.retry ? (
          <p className="text-xs text-muted-foreground">
            Retrying automatically at {formatClock(task.retry.at)} (attempt {task.retry.attempt} of{" "}
            {task.retry.maxAttempts}).
          </p>
        ) : null}
        {task.ruleName ? (
          <p className="text-xs text-muted-foreground">Rule: {task.ruleName}</p>
        ) : null}
        {task.status === "paused" && task.note ? (
          <p className="text-xs text-muted-foreground">{task.note}</p>
        ) : null}
        {actionError ? (
          <p role="alert" className="text-xs text-destructive">
            {actionError}
          </p>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {primaryActions(task).map((action) => {
          const { label, icon: Icon } = ACTION_META[action];
          return (
            <Button
              key={action}
              variant="ghost"
              size="icon"
              aria-label={`${label} ${name}`}
              title={label}
              disabled={pending !== null}
              onClick={() => void run(action)}
            >
              {pending === action ? <Loader2 className="animate-spin" /> : <Icon />}
            </Button>
          );
        })}
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              aria-label={`More actions for ${name}`}
              title="More"
              disabled={pending !== null}
            >
              <MoreHorizontal />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem
              onSelect={() => {
                void navigator.clipboard.writeText(task.url);
              }}
            >
              <Copy /> Copy link
            </DropdownMenuItem>
            {task.pageUrl ? (
              <DropdownMenuItem
                onSelect={() => {
                  void navigator.clipboard.writeText(task.pageUrl ?? "");
                }}
              >
                <Copy /> Copy source page link
              </DropdownMenuItem>
            ) : null}
            {menu.length > 0 ? <DropdownMenuSeparator /> : null}
            {menu.map((action) => {
              const { label, icon: Icon } = ACTION_META[action];
              return (
                <DropdownMenuItem
                  key={action}
                  destructive={action === "remove"}
                  onSelect={() => void run(action)}
                >
                  <Icon /> {label}
                </DropdownMenuItem>
              );
            })}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </li>
  );
}

function StatusIcon({ task }: { task: DownloadTask }) {
  const base = "size-4 shrink-0";
  switch (task.status) {
    case "completed":
      return <CheckCircle2 aria-hidden className={cn(base, "text-primary")} />;
    case "failed":
      return <AlertCircle aria-hidden className={cn(base, "text-destructive")} />;
    case "paused":
      return <Pause aria-hidden className={cn(base, "text-muted-foreground")} />;
    case "cancelled":
      return <X aria-hidden className={cn(base, "text-muted-foreground")} />;
    case "queued":
      return <ArrowDownToLine aria-hidden className={cn(base, "text-muted-foreground")} />;
    case "extracting":
    case "downloading":
    case "processing":
      return <Loader2 aria-hidden className={cn(base, "animate-spin text-primary")} />;
  }
}

/** "14:05", or "Tue 14:05" when it isn't today. */
function formatClock(iso: string): string {
  const d = new Date(iso);
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return d.toDateString() === new Date().toDateString()
    ? time
    : `${d.toLocaleDateString([], { weekday: "short" })} ${time}`;
}
