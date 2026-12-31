import { AlertCircle, Download, Loader2, Pause, Play, Plus, Search, SearchX } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";
import { Button } from "@/components/ui/button";
import { formatSpeed } from "@/lib/format";
import { toIpcError } from "@/lib/ipc/commands";
import { cn } from "@/lib/utils";
import { useDownloadsStore } from "@/stores/downloads-store";

import { AddDownloadDialog } from "./AddDownloadDialog";
import { AutomationBanner } from "./AutomationBanner";
import { DownloadRow } from "./DownloadRow";
import { EngineBanner } from "./EngineBanner";
import { SlowModeControl } from "./SlowModeControl";
import {
  FILTERS,
  GROUP_LABEL,
  filterCounts,
  queueSummary,
  sections,
  type DownloadFilter,
} from "./model";

export function DownloadsScreen() {
  const downloads = useDownloadsStore((s) => s.downloads);
  const stats = useDownloadsStore((s) => s.stats);
  const health = useDownloadsStore((s) => s.health);
  const engineSettings = useDownloadsStore((s) => s.engineSettings);
  const load = useDownloadsStore((s) => s.load);
  const run = useDownloadsStore((s) => s.run);
  const pauseEverything = useDownloadsStore((s) => s.pauseAll);
  const resumeEverything = useDownloadsStore((s) => s.resumeAll);

  const [adding, setAdding] = useState(false);
  const [filter, setFilter] = useState<DownloadFilter>("all");
  const [query, setQuery] = useState("");
  const [bulk, setBulk] = useState<"pause" | "resume" | null>(null);
  const [bulkError, setBulkError] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  // ⌘N adds a download, ⌘F focuses search (Ctrl on Windows/Linux).
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return;
      const key = event.key.toLowerCase();
      if (key === "n") {
        event.preventDefault();
        setAdding(true);
      } else if (key === "f") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  const summary = queueSummary(downloads);
  const counts = filterCounts(downloads);
  const visible = sections(downloads, filter, query);
  const canPauseAll = summary.downloading + summary.waiting > 0;
  const canResumeAll = summary.paused > 0;

  async function runBulk(kind: "pause" | "resume") {
    setBulk(kind);
    setBulkError(null);
    try {
      await (kind === "pause" ? pauseEverything() : resumeEverything());
    } catch (e) {
      setBulkError(toIpcError(e).message);
    } finally {
      setBulk(null);
    }
  }

  return (
    <>
      <ScreenHeader
        title="Downloads"
        description={describe(
          summary,
          engineSettings?.maxConcurrentDownloads,
          stats?.downloadSpeedBps,
        )}
        actions={
          <div className="flex items-center gap-2">
            <SlowModeControl onError={setBulkError} />
            {canResumeAll ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={bulk !== null}
                onClick={() => void runBulk("resume")}
              >
                {bulk === "resume" ? <Loader2 className="animate-spin" /> : <Play />}
                Resume all
              </Button>
            ) : null}
            {canPauseAll ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={bulk !== null}
                onClick={() => void runBulk("pause")}
              >
                {bulk === "pause" ? <Loader2 className="animate-spin" /> : <Pause />}
                Pause all
              </Button>
            ) : null}
            <Button
              size="sm"
              aria-keyshortcuts="Meta+N"
              onClick={() => {
                setAdding(true);
              }}
            >
              <Plus />
              Add download
            </Button>
          </div>
        }
      />
      <EngineBanner health={health} />
      <AutomationBanner />
      {bulkError ? (
        <p role="alert" className="mx-8 mb-3 text-sm text-destructive">
          {bulkError}
        </p>
      ) : null}
      <AddDownloadDialog open={adding} onOpenChange={setAdding} />

      {load.status === "loading" || load.status === "idle" ? (
        <p role="status" className="flex items-center gap-2 px-8 text-sm text-muted-foreground">
          <Loader2 aria-hidden className="size-4 animate-spin" />
          Loading downloads…
        </p>
      ) : load.status === "error" ? (
        <div role="alert" className="flex items-start gap-2 px-8 text-sm text-destructive">
          <AlertCircle aria-hidden className="mt-0.5 size-4" />
          <span className="selectable">Couldn’t load downloads: {load.message}</span>
        </div>
      ) : counts.all === 0 ? (
        <EmptyState
          icon={Download}
          title="No downloads yet"
          description="Add a direct HTTP or HTTPS link to start downloading (⌘N)."
        />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-3 px-8 pb-3">
            <div role="tablist" aria-label="Filter downloads" className="flex gap-1">
              {FILTERS.map((f) => (
                <button
                  key={f.key}
                  type="button"
                  role="tab"
                  aria-selected={filter === f.key}
                  onClick={() => {
                    setFilter(f.key);
                  }}
                  className={cn(
                    "h-7 rounded-md px-2.5 text-xs font-medium transition-colors",
                    filter === f.key
                      ? "bg-accent text-accent-foreground"
                      : "text-muted-foreground hover:bg-accent/50 hover:text-accent-foreground",
                  )}
                >
                  {f.label} <span className="tabular-nums opacity-70">{counts[f.key]}</span>
                </button>
              ))}
            </div>
            <label className="relative ml-auto">
              <span className="sr-only">Search downloads</span>
              <Search
                aria-hidden
                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
              />
              <input
                ref={searchRef}
                type="search"
                placeholder="Search  ⌘F"
                aria-keyshortcuts="Meta+F"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Escape") setQuery("");
                }}
                className="h-8 w-56 rounded-md border bg-background pr-3 pl-8 text-sm outline-none placeholder:text-muted-foreground/60 focus-visible:border-primary"
              />
            </label>
          </div>

          {visible.length === 0 ? (
            <EmptyState
              icon={SearchX}
              title="Nothing matches"
              description={
                query ? `No downloads match “${query.trim()}”.` : "No downloads in this view."
              }
            />
          ) : (
            <div className="pb-8">
              {visible.map((section) => (
                <section
                  key={section.group}
                  aria-label={GROUP_LABEL[section.group]}
                  className="mb-4"
                >
                  <h2 className="px-8 pb-1 text-xs font-medium tracking-wide text-muted-foreground uppercase">
                    {GROUP_LABEL[section.group]}{" "}
                    <span className="tabular-nums">({section.tasks.length})</span>
                  </h2>
                  <ul>
                    {section.tasks.map((task) => (
                      <DownloadRow key={task.id} task={task} onAction={run} />
                    ))}
                  </ul>
                </section>
              ))}
            </div>
          )}
        </>
      )}
    </>
  );
}

function describe(
  summary: ReturnType<typeof queueSummary>,
  slots: number | undefined,
  speed: number | undefined,
): string {
  const parts: string[] = [];
  if (summary.downloading > 0) {
    parts.push(
      slots
        ? `${String(summary.downloading)} of ${String(slots)} slots in use`
        : `${String(summary.downloading)} downloading`,
    );
    if (speed !== undefined) parts.push(formatSpeed(speed));
  }
  if (summary.waiting > 0) parts.push(`${String(summary.waiting)} queued`);
  if (summary.paused > 0) parts.push(`${String(summary.paused)} paused`);
  return parts.length > 0 ? parts.join(" · ") : "Active, queued and finished downloads.";
}
