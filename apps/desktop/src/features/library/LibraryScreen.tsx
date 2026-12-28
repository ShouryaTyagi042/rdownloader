import type { Category, LibraryItem, LibrarySort } from "@rdownloader/shared";
import {
  AlertTriangle,
  Copy,
  ExternalLink,
  FileQuestion,
  FileText,
  FolderSearch,
  GraduationCap,
  Image as ImageIcon,
  LibraryBig,
  Loader2,
  type LucideIcon,
  MoreHorizontal,
  Music,
  Podcast,
  RefreshCw,
  Search,
  Tag,
  Video,
} from "lucide-react";
import { useEffect, useId, type ReactNode } from "react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";
import { useLibraryStore } from "@/stores/library-store";

import { CATEGORIES, CATEGORY_LABEL, FILTERS, facts, thumbnailUrl } from "./library-model";

const ICONS: Record<Category, LucideIcon> = {
  video: Video,
  audio: Music,
  podcast: Podcast,
  course: GraduationCap,
  image: ImageIcon,
  document: FileText,
  other: FileQuestion,
};

const SORTS: readonly { key: LibrarySort; label: string }[] = [
  { key: "recent", label: "Recently downloaded" },
  { key: "title", label: "Title" },
  { key: "size", label: "Largest first" },
  { key: "duration", label: "Longest first" },
];

export function LibraryScreen() {
  const { page, filter, search, sort, error, actionError } = useLibraryStore();
  const { init, setFilter, setSearch, setSort, rescan } = useLibraryStore.getState();
  const ids = { search: useId(), sort: useId() };

  useEffect(() => {
    void init();
  }, [init]);

  const empty = page?.counts.all === 0 && search.trim() === "";
  const showRecent =
    page !== null && filter === "all" && search.trim() === "" && page.recent.length > 0;

  return (
    <>
      <ScreenHeader
        title="Library"
        description="Everything you've downloaded, sorted by type."
        actions={
          page &&
          (page.pending > 0 || page.items.some((i) => i.missing || i.status === "failed")) ? (
            <Button variant="ghost" size="sm" onClick={() => void rescan()}>
              <RefreshCw /> Rescan
            </Button>
          ) : null
        }
      />
      <div className="space-y-5 px-8 pb-8">
        {page && !page.toolsAvailable ? (
          <p
            role="alert"
            className="flex items-start gap-2 rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground"
          >
            <AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0" />
            FFmpeg wasn’t found, so durations, resolutions and thumbnails aren’t available. Install
            it (for example with Homebrew: brew install ffmpeg) and restart RDownloader.
          </p>
        ) : null}
        {error ? (
          <p role="alert" className="selectable text-sm text-destructive">
            Couldn’t load the library: {error.message}
          </p>
        ) : null}
        {actionError ? (
          <p role="alert" className="selectable text-sm text-destructive">
            {actionError}
          </p>
        ) : null}

        {empty ? (
          <EmptyState
            icon={LibraryBig}
            title="Your library is empty"
            description="Finished downloads appear here with their metadata and thumbnails."
          />
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-3">
              <div className="relative min-w-56 flex-1">
                <Search
                  aria-hidden
                  className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                />
                <label htmlFor={ids.search} className="sr-only">
                  Search library
                </label>
                <input
                  id={ids.search}
                  type="search"
                  placeholder="Search titles and file names"
                  value={search}
                  onChange={(e) => {
                    setSearch(e.target.value);
                  }}
                  className="h-9 w-full rounded-md border bg-background pr-3 pl-8 text-sm outline-none placeholder:text-muted-foreground/60 focus-visible:border-primary"
                />
              </div>
              <label htmlFor={ids.sort} className="sr-only">
                Sort by
              </label>
              <select
                id={ids.sort}
                value={sort}
                onChange={(e) => {
                  setSort(e.target.value as LibrarySort);
                }}
                className="h-9 rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary"
              >
                {SORTS.map((s) => (
                  <option key={s.key} value={s.key}>
                    {s.label}
                  </option>
                ))}
              </select>
            </div>

            <div role="toolbar" aria-label="Filter by type" className="flex flex-wrap gap-1">
              {FILTERS.map((f) => {
                const count = page?.counts[f.count] ?? 0;
                if (f.key !== "all" && count === 0 && filter !== f.key) return null;
                return (
                  <button
                    key={f.key}
                    type="button"
                    aria-pressed={filter === f.key}
                    onClick={() => {
                      setFilter(f.key);
                    }}
                    className={cn(
                      "h-8 rounded-md px-3 text-sm transition-colors",
                      filter === f.key
                        ? "bg-accent text-accent-foreground"
                        : "text-muted-foreground hover:bg-accent/50",
                    )}
                  >
                    {f.label} <span className="tabular-nums opacity-70">{count}</span>
                  </button>
                );
              })}
            </div>

            {page && page.pending > 0 ? (
              <p role="status" className="flex items-center gap-2 text-xs text-muted-foreground">
                <Loader2 aria-hidden className="size-3.5 animate-spin" />
                Reading metadata for {page.pending} {page.pending === 1 ? "item" : "items"}…
              </p>
            ) : null}

            {showRecent ? (
              <section aria-labelledby="recent-heading" className="space-y-2">
                <h2 id="recent-heading" className="text-xs font-medium text-muted-foreground">
                  Recently downloaded
                </h2>
                <ul className="flex gap-3 overflow-x-auto pb-1">
                  {page.recent.map((item) => (
                    <li key={item.id} className="w-40 shrink-0">
                      <button
                        type="button"
                        onClick={() => void useLibraryStore.getState().open(item.id)}
                        disabled={item.missing}
                        className="w-full space-y-1 text-left disabled:opacity-50"
                        aria-label={`Open ${item.title}`}
                      >
                        <Thumb item={item} className="h-[5.6rem] w-40" />
                        <span className="block truncate text-xs">{item.title}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}

            {page?.items.length === 0 ? (
              <p className="py-10 text-center text-sm text-muted-foreground">
                Nothing matches{search.trim() ? ` “${search.trim()}”` : ""}.
              </p>
            ) : null}

            {page && page.items.length > 0 ? (
              <section aria-label="Library items" className="space-y-2">
                <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-4">
                  {page.items.map((item) => (
                    <Card key={item.id} item={item} />
                  ))}
                </ul>
                {page.total > page.items.length ? (
                  <p className="text-xs text-muted-foreground">
                    Showing {page.items.length} of {page.total}. Search or filter to narrow it down.
                  </p>
                ) : null}
              </section>
            ) : null}
          </>
        )}
      </div>
    </>
  );
}

function Thumb({ item, className }: { item: LibraryItem; className?: string }) {
  const Icon = ICONS[item.category];
  return (
    <span
      className={cn(
        "relative flex items-center justify-center overflow-hidden rounded-md bg-muted",
        className,
      )}
    >
      {item.hasThumbnail ? (
        <img src={thumbnailUrl(item)} alt="" loading="lazy" className="size-full object-cover" />
      ) : (
        <Icon aria-hidden className="size-7 text-muted-foreground/60" />
      )}
    </span>
  );
}

function Card({ item }: { item: LibraryItem }) {
  const { open, reveal, setCategory } = useLibraryStore.getState();
  const detail = facts(item);
  return (
    <li
      aria-label={item.title}
      className={cn("group space-y-2 rounded-lg border p-2", item.missing && "opacity-60")}
    >
      <button
        type="button"
        className="block w-full disabled:cursor-default"
        disabled={item.missing}
        onClick={() => void open(item.id)}
        aria-label={`Open ${item.title}`}
      >
        <Thumb item={item} className="aspect-video w-full" />
      </button>
      <div className="flex items-start gap-1 px-1">
        <div className="min-w-0 flex-1 space-y-0.5">
          <p className="selectable truncate text-sm font-medium" title={item.title}>
            {item.title}
          </p>
          <p className="truncate text-xs text-muted-foreground" title={item.filename}>
            {detail || item.filename}
          </p>
          <div className="flex flex-wrap gap-1 pt-1">
            <Badge>
              {CATEGORY_LABEL[item.category]}
              {item.categoryOverridden ? " (set by you)" : ""}
            </Badge>
            {item.status === "pending" ? <Badge>Processing…</Badge> : null}
            {item.missing ? <Badge tone="warn">File missing</Badge> : null}
            {item.duplicateCount > 0 ? (
              <Badge tone="warn">
                <Copy aria-hidden className="size-3" />
                {item.duplicateCount === 1
                  ? "1 duplicate"
                  : `${String(item.duplicateCount)} duplicates`}
              </Badge>
            ) : null}
            {item.status === "failed" ? (
              <Badge tone="warn" title={item.error ?? undefined}>
                Couldn’t read
              </Badge>
            ) : null}
          </div>
        </div>
        <Button
          variant="ghost"
          size="icon"
          className="size-8"
          aria-label={`Show ${item.title} in Finder`}
          title="Show in Finder"
          disabled={item.missing}
          onClick={() => void reveal(item.id)}
        >
          <FolderSearch />
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              className="size-8"
              aria-label={`More actions for ${item.title}`}
              title="More"
            >
              <MoreHorizontal />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem disabled={item.missing} onSelect={() => void open(item.id)}>
              <ExternalLink /> Open
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            {CATEGORIES.map((c) => (
              <DropdownMenuItem
                key={c}
                disabled={c === item.category}
                onSelect={() => void setCategory(item.id, c)}
              >
                <Tag /> Mark as {CATEGORY_LABEL[c].toLowerCase()}
              </DropdownMenuItem>
            ))}
            {item.categoryOverridden ? (
              <DropdownMenuItem onSelect={() => void setCategory(item.id, null)}>
                <RefreshCw /> Use automatic category
              </DropdownMenuItem>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </li>
  );
}

function Badge({
  children,
  tone = "muted",
  title,
}: {
  children: ReactNode;
  tone?: "muted" | "warn";
  title?: string | undefined;
}) {
  return (
    <span
      title={title}
      className={cn(
        "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px]",
        tone === "muted" ? "bg-muted text-muted-foreground" : "bg-destructive/10 text-destructive",
      )}
    >
      {children}
    </span>
  );
}
