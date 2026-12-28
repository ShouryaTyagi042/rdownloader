import type { PlaylistItemView, PlaylistView } from "@rdownloader/shared";
import {
  AlertCircle,
  CheckCircle2,
  CircleSlash,
  Download,
  ListChecks,
  ListVideo,
  Loader2,
  RefreshCw,
  X,
} from "lucide-react";
import { useId } from "react";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { formatDuration } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useDownloadsStore } from "@/stores/downloads-store";
import { useNavigationStore } from "@/stores/navigation-store";
import { usePlaylistStore } from "@/stores/playlist-store";

import {
  PROFILES,
  TEMPLATE_PRESETS,
  entryStatus,
  playlistProgress,
  previewName,
  resultSummary,
  skipText,
  templateError,
  type EntryStatus,
} from "./playlist-model";

export function PlaylistPanel() {
  const load = usePlaylistStore((s) => s.load);
  const close = usePlaylistStore((s) => s.close);

  if (load.status === "idle") return null;
  if (load.status === "loading") {
    return (
      <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
        <Loader2 aria-hidden className="size-4 animate-spin" />
        Loading the playlist…
      </p>
    );
  }
  if (load.status === "error") {
    return (
      <div
        role="alert"
        className="flex items-start gap-2 rounded-md bg-destructive/10 px-4 py-3 text-sm text-destructive"
      >
        <AlertCircle aria-hidden className="mt-0.5 size-4 shrink-0" />
        <span className="selectable flex-1">{load.error.message}</span>
        <Button variant="ghost" size="sm" onClick={close}>
          Dismiss
        </Button>
      </div>
    );
  }
  return <PlaylistDetail view={load.view} />;
}

function PlaylistDetail({ view }: { view: PlaylistView }) {
  const { selected, options, submitting, result, submitError } = usePlaylistStore();
  const { importUrl, close, toggle, selectAll, selectNone, setOptions, download } =
    usePlaylistStore.getState();
  const downloads = useDownloadsStore((s) => s.downloads);
  const progress = playlistProgress(view.items, downloads);
  const error = templateError(options.nameTemplate);
  const selectedCount = view.items.filter((i) => selected.has(i.entryId)).length;
  const ids = { profile: useId(), template: useId(), hint: useId() };
  const first = view.items.find((i) => selected.has(i.entryId)) ?? view.items[0];
  const inputClass =
    "h-8 rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary";

  return (
    <section aria-label={`Playlist ${view.title}`} className="space-y-5">
      <header className="flex gap-4">
        {view.thumbnail ? (
          <img
            src={view.thumbnail}
            alt=""
            className="h-20 w-36 shrink-0 rounded-md bg-muted object-cover"
            referrerPolicy="no-referrer"
          />
        ) : null}
        <div className="min-w-0 flex-1 space-y-1">
          <h2 className="selectable text-base font-medium">{view.title}</h2>
          <p className="flex items-center gap-1.5 text-sm text-muted-foreground">
            <ListVideo aria-hidden className="size-4" />
            {view.items.length} items · {view.extractor}
          </p>
        </div>
        <div className="flex shrink-0 gap-1">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void importUrl(view.sourceUrl, true)}
            aria-label="Refresh playlist"
          >
            <RefreshCw />
          </Button>
          <Button variant="ghost" size="sm" onClick={close} aria-label="Close playlist">
            <X />
          </Button>
        </div>
      </header>

      {progress.started > 0 ? (
        <div className="space-y-1.5">
          <Progress
            label="Playlist progress"
            value={progress.completed / Math.max(progress.started, 1)}
            tone={progress.failed > 0 && progress.active === 0 ? "error" : "default"}
          />
          <p className="text-xs text-muted-foreground tabular-nums">{progressText(progress)}</p>
        </div>
      ) : null}

      <fieldset className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-3 text-sm">
        <legend className="sr-only">Batch options</legend>
        <label htmlFor={ids.profile} className="text-muted-foreground">
          Quality
        </label>
        <select
          id={ids.profile}
          value={options.profile}
          onChange={(e) => {
            setOptions({ profile: e.target.value as typeof options.profile });
          }}
          className={cn(inputClass, "w-56")}
        >
          {PROFILES.map((p) => (
            <option key={p.key} value={p.key}>
              {p.label}
            </option>
          ))}
        </select>

        <label htmlFor={ids.template} className="text-muted-foreground">
          File names
        </label>
        <div className="space-y-1">
          <div className="flex gap-2">
            <input
              id={ids.template}
              value={options.nameTemplate}
              aria-invalid={error !== null}
              aria-describedby={ids.hint}
              onChange={(e) => {
                setOptions({ nameTemplate: e.target.value });
              }}
              className={cn(inputClass, "w-64 font-mono text-xs", error && "border-destructive")}
            />
            <select
              aria-label="Name presets"
              value=""
              onChange={(e) => {
                if (e.target.value) setOptions({ nameTemplate: e.target.value });
              }}
              className={cn(inputClass, "w-36")}
            >
              <option value="">Presets…</option>
              {TEMPLATE_PRESETS.map((p) => (
                <option key={p.template} value={p.template}>
                  {p.label}
                </option>
              ))}
            </select>
          </div>
          <p
            id={ids.hint}
            className={cn("text-xs", error ? "text-destructive" : "text-muted-foreground")}
          >
            {error ??
              (first
                ? `e.g. “${previewName(options.nameTemplate, first, view.items.length, view.title)}”`
                : "")}
          </p>
        </div>

        <span />
        <div className="flex flex-wrap gap-x-5 gap-y-1">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              className="accent-[var(--color-primary)]"
              checked={options.subfolder}
              onChange={(e) => {
                setOptions({ subfolder: e.target.checked });
              }}
            />
            Save in a “{view.title}” folder
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              className="accent-[var(--color-primary)]"
              checked={options.skipExisting}
              onChange={(e) => {
                setOptions({ skipExisting: e.target.checked });
              }}
            />
            Skip items already downloaded
          </label>
        </div>
      </fieldset>

      <div className="space-y-2">
        <div className="flex items-center gap-2 text-sm">
          <ListChecks aria-hidden className="size-4 text-muted-foreground" />
          <span role="status" className="flex-1 tabular-nums">
            {selectedCount} of {view.items.length} selected
          </span>
          <Button variant="ghost" size="sm" onClick={selectAll}>
            Select all
          </Button>
          <Button variant="ghost" size="sm" onClick={selectNone}>
            Select none
          </Button>
        </div>
        <ol aria-label="Playlist entries" className="divide-y divide-border/60 rounded-md border">
          {view.items.map((item) => (
            <Entry
              key={item.entryId}
              item={item}
              checked={selected.has(item.entryId)}
              status={entryStatus(item, downloads)}
              onToggle={toggle}
            />
          ))}
        </ol>
      </div>

      {submitError ? (
        <p role="alert" className="selectable text-sm text-destructive">
          {submitError}
        </p>
      ) : null}
      {result ? (
        <div role="status" className="space-y-1 text-sm">
          <p className="flex items-center gap-2">
            <CheckCircle2 aria-hidden className="size-4 text-primary" />
            {resultSummary(result)}.
            {result.queued.length > 0 ? (
              <button
                type="button"
                className="text-primary underline-offset-2 hover:underline"
                onClick={() => {
                  useNavigationStore.getState().setView("downloads");
                }}
              >
                View downloads
              </button>
            ) : null}
          </p>
          {result.failed.length > 0 ? (
            <ul className="space-y-0.5 pl-6 text-destructive">
              {result.failed.map((f) => (
                <li key={f.entryId} className="selectable">
                  {titleOf(view, f.entryId)}: {f.message}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}

      <div className="flex gap-2">
        <Button
          disabled={submitting || selectedCount === 0 || error !== null}
          onClick={() => void download("selected")}
        >
          {submitting ? <Loader2 className="animate-spin" /> : <Download />}
          Download selected ({selectedCount})
        </Button>
        <Button
          variant="ghost"
          disabled={submitting || view.items.length === 0 || error !== null}
          onClick={() => void download("all")}
        >
          Download all
        </Button>
      </div>
    </section>
  );
}

function titleOf(view: PlaylistView, entryId: string): string {
  const item = view.items.find((i) => i.entryId === entryId);
  return item?.title ?? item?.url ?? entryId;
}

function progressText(p: ReturnType<typeof playlistProgress>): string {
  const parts = [`${String(p.completed)} of ${String(p.started)} downloaded`];
  if (p.active > 0) parts.push(`${String(p.active)} in progress`);
  if (p.failed > 0) parts.push(`${String(p.failed)} failed`);
  if (p.skipped > 0) parts.push(`${String(p.skipped)} skipped`);
  return parts.join(" · ");
}

function Entry({
  item,
  checked,
  status,
  onToggle,
}: {
  item: PlaylistItemView;
  checked: boolean;
  status: EntryStatus;
  onToggle: (entryId: string) => void;
}) {
  const title = item.title ?? item.url;
  return (
    <li>
      <label
        className={cn(
          "flex cursor-pointer items-center gap-3 px-3 py-2 text-sm transition-colors",
          checked ? "bg-primary/5" : "hover:bg-accent/40",
        )}
      >
        <input
          type="checkbox"
          aria-label={title}
          checked={checked}
          onChange={() => {
            onToggle(item.entryId);
          }}
          className="accent-[var(--color-primary)]"
        />
        <span className="w-6 text-right text-muted-foreground tabular-nums">{item.position}</span>
        {item.thumbnail ? (
          <img
            src={item.thumbnail}
            alt=""
            loading="lazy"
            referrerPolicy="no-referrer"
            className="h-9 w-16 shrink-0 rounded bg-muted object-cover"
          />
        ) : (
          <span aria-hidden className="h-9 w-16 shrink-0 rounded bg-muted" />
        )}
        <span className="min-w-0 flex-1 truncate">{title}</span>
        <StatusBadge status={status} />
        <span className="w-14 text-right text-muted-foreground tabular-nums">
          {item.duration !== null ? formatDuration(item.duration) : ""}
        </span>
      </label>
    </li>
  );
}

function StatusBadge({ status }: { status: EntryStatus }) {
  const base = "shrink-0 rounded px-1.5 py-0.5 text-xs";
  switch (status.kind) {
    case "new":
      return null;
    case "skipped":
      return (
        <span className={cn(base, "flex items-center gap-1 bg-muted text-muted-foreground")}>
          <CircleSlash aria-hidden className="size-3" />
          Skipped: {skipText(status.reason)}
        </span>
      );
    case "queued":
      return <span className={cn(base, "bg-muted text-muted-foreground")}>Queued</span>;
    case "active":
      return (
        <span className={cn(base, "bg-primary/10 text-primary tabular-nums")}>
          {status.label}
          {status.percent !== undefined ? ` ${String(status.percent)}%` : "…"}
        </span>
      );
    case "paused":
      return <span className={cn(base, "bg-muted text-muted-foreground")}>Paused</span>;
    case "completed":
      return <span className={cn(base, "bg-primary/10 text-primary")}>Downloaded</span>;
    case "failed":
      return (
        <span title={status.message} className={cn(base, "bg-destructive/10 text-destructive")}>
          Failed
        </span>
      );
    case "cancelled":
      return <span className={cn(base, "bg-muted text-muted-foreground")}>Cancelled</span>;
  }
}

export function RecentPlaylists() {
  const recent = usePlaylistStore((s) => s.recent);
  const open = usePlaylistStore((s) => s.open);
  if (recent.length === 0) return null;
  return (
    <section aria-labelledby="recent-playlists" className="space-y-2">
      <h2 id="recent-playlists" className="text-xs font-medium text-muted-foreground">
        Recent playlists
      </h2>
      <ul className="divide-y divide-border/60 rounded-md border">
        {recent.map((p) => (
          <li key={p.id}>
            <button
              type="button"
              onClick={() => void open(p.id)}
              className="flex w-full items-center gap-3 px-3 py-2 text-left text-sm hover:bg-accent/40"
            >
              <ListVideo aria-hidden className="size-4 text-muted-foreground" />
              <span className="min-w-0 flex-1 truncate">{p.title}</span>
              <span className="text-xs text-muted-foreground tabular-nums">
                {p.queuedCount} of {p.entryCount} added
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
