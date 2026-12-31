import {
  AlertCircle,
  Check,
  ChevronDown,
  Download,
  Folder,
  Loader2,
  Pause,
  Play,
  Plus,
  Search,
  SearchX,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { formatSpeed } from "@/lib/format";
import { toIpcError } from "@/lib/ipc/commands";
import { cn } from "@/lib/utils";
import { useDownloadsStore } from "@/stores/downloads-store";

import { AddDownloadDialog } from "./AddDownloadDialog";
import { AutomationBanner } from "./AutomationBanner";
import { DownloadRow } from "./DownloadRow";
import { EngineBanner } from "./EngineBanner";
import { SelectionBar } from "./SelectionBar";
import { SlowModeControl } from "./SlowModeControl";
import {
  FILTERS,
  GROUP_LABEL,
  filterCounts,
  folders,
  queueSummary,
  rangeBetween,
  sections,
  type DownloadFilter,
  type FolderEntry,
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
  const [folderChoice, setFolder] = useState<string | null>(null);
  const [selection, setSelection] = useState<ReadonlySet<string>>(new Set());
  const anchorRef = useRef<string | null>(null);
  const [bulk, setBulk] = useState<"pause" | "resume" | null>(null);
  const [bulkError, setBulkError] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const summary = queueSummary(downloads);
  const counts = filterCounts(downloads);
  const folderList = folders(downloads);
  // Forget a folder once nothing is downloading to it any more.
  const folder = folderList.some((f) => f.path === folderChoice) ? folderChoice : null;
  const visible = sections(downloads, filter, query, folder);
  const visibleIds = visible.flatMap((s) => s.tasks.map((t) => t.id));
  // Bulk actions apply to what is selected and on screen, nothing hidden.
  const selectedTasks = visible.flatMap((s) => s.tasks.filter((t) => selection.has(t.id)));
  const canPauseAll = summary.downloading + summary.waiting > 0;
  const canResumeAll = summary.paused > 0;

  function setSelected(ids: readonly string[], on: boolean) {
    setSelection((prev) => {
      const next = new Set(prev);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  }

  function toggle(id: string, range: boolean) {
    const anchor = anchorRef.current;
    const on = !selection.has(id);
    if (range && anchor !== null) {
      setSelected(rangeBetween(visibleIds, anchor, id), selection.has(anchor));
    } else {
      setSelected([id], on);
    }
    anchorRef.current = id;
  }

  function clearSelection() {
    setSelection(new Set());
    anchorRef.current = null;
  }

  const allShownSelected = visibleIds.length > 0 && selectedTasks.length === visibleIds.length;
  const visibleKey = visibleIds.join("\n");

  // ⌘N adds a download, ⌘F focuses search, ⌘A selects every shown download and
  // Escape clears the selection (Ctrl on Windows/Linux).
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      const typing =
        target instanceof HTMLInputElement && target.type !== "checkbox"
          ? true
          : target instanceof HTMLTextAreaElement || target?.isContentEditable === true;
      const inDialog = target?.closest('[role="dialog"], [role="menu"]') != null;
      if (event.key === "Escape" && !typing && !inDialog) {
        setSelection(new Set());
        anchorRef.current = null;
        return;
      }
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return;
      const key = event.key.toLowerCase();
      if (key === "a" && !typing && !inDialog) {
        event.preventDefault();
        const ids = visibleKey === "" ? [] : visibleKey.split("\n");
        setSelection((prev) => new Set([...prev, ...ids]));
      } else if (key === "n") {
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
  }, [visibleKey]);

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
            <Checkbox
              aria-label="Select all shown downloads"
              title="Select all shown (⌘A)"
              disabled={visibleIds.length === 0}
              checked={allShownSelected}
              indeterminate={selectedTasks.length > 0 && !allShownSelected}
              onChange={() => {
                if (allShownSelected) clearSelection();
                else setSelected(visibleIds, true);
              }}
            />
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
            {folderList.length > 1 ? (
              <FolderMenu
                folders={folderList}
                folder={folder}
                onChange={setFolder}
                onSelectFolder={(path) => {
                  setFolder(path);
                  setSelection(
                    new Set(
                      sections(downloads, filter, query, path).flatMap((s) =>
                        s.tasks.map((t) => t.id),
                      ),
                    ),
                  );
                }}
              />
            ) : null}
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

          {selectedTasks.length > 0 ? (
            <SelectionBar selected={selectedTasks} onAction={run} onClear={clearSelection} />
          ) : null}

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
                  <SectionHeading
                    label={GROUP_LABEL[section.group]}
                    ids={section.tasks.map((t) => t.id)}
                    selection={selection}
                    onSelect={setSelected}
                  />
                  <ul>
                    {section.tasks.map((task) => (
                      <DownloadRow
                        key={task.id}
                        task={task}
                        onAction={run}
                        selected={selection.has(task.id)}
                        onToggleSelect={toggle}
                      />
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

function SectionHeading({
  label,
  ids,
  selection,
  onSelect,
}: {
  label: string;
  ids: readonly string[];
  selection: ReadonlySet<string>;
  onSelect: (ids: readonly string[], on: boolean) => void;
}) {
  const picked = ids.filter((id) => selection.has(id)).length;
  const all = picked === ids.length;
  return (
    <h2 className="flex items-center gap-4 px-8 pb-1 text-xs font-medium tracking-wide text-muted-foreground uppercase">
      <Checkbox
        aria-label={`Select all ${label.toLowerCase()}`}
        checked={all}
        indeterminate={picked > 0 && !all}
        onChange={() => {
          onSelect(ids, !all);
        }}
      />
      <span>
        {label} <span className="tabular-nums">({ids.length})</span>
      </span>
    </h2>
  );
}

/** Narrows the list to one destination folder, or selects everything in it. */
function FolderMenu({
  folders: entries,
  folder,
  onChange,
  onSelectFolder,
}: {
  folders: readonly FolderEntry[];
  folder: string | null;
  onChange: (folder: string | null) => void;
  onSelectFolder: (folder: string) => void;
}) {
  const current = entries.find((f) => f.path === folder);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant={current ? "outline" : "ghost"}
          size="sm"
          className="h-7 max-w-64 px-2.5 text-xs"
          aria-label={current ? `Folder: ${current.label}` : "Folder: all folders"}
          title={current?.path}
        >
          <Folder />
          <span className="truncate">{current ? current.label : "All folders"}</span>
          <ChevronDown />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="max-w-96">
        <DropdownMenuItem
          onSelect={() => {
            onChange(null);
          }}
        >
          {folder === null ? <Check /> : <span className="size-4" />}
          All folders
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        {entries.map((f) => (
          <div key={f.path} className="group/folder flex items-center">
            <DropdownMenuItem
              className="min-w-0 flex-1"
              title={f.path}
              onSelect={() => {
                onChange(f.path);
              }}
            >
              {folder === f.path ? <Check /> : <span className="size-4" />}
              <span className="truncate">{f.label}</span>
              <span className="ml-auto pl-3 text-xs text-muted-foreground tabular-nums">
                {f.count}
              </span>
            </DropdownMenuItem>
            <DropdownMenuItem
              className="shrink-0 text-xs text-muted-foreground"
              aria-label={`Select all in ${f.label}`}
              onSelect={() => {
                onSelectFolder(f.path);
              }}
            >
              Select all
            </DropdownMenuItem>
          </div>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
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
