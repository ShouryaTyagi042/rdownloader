import { subfolderName, type BridgeTask } from "@rdownloader/shared";
import {
  AlertTriangle,
  Clapperboard,
  Download,
  Layers,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  Scan,
  Settings as SettingsIcon,
  X,
} from "lucide-react";
import { useState } from "react";

import { isHttpUrl, type DetectedMedia } from "@/lib/detect";
import { chooseVariant, variantLabels, type MediaGroup } from "@/lib/groups";
import { mediaKey } from "@/lib/identity";
import {
  MIN_VIDEO_MB_LIMIT,
  QUALITIES,
  defaultBatchFolder,
  type Quality,
  type Settings,
} from "@/lib/settings";

import { STATUS_TEXT, formatBytes, percent, visibleDownloads, type PopupState } from "./state";

export interface PopupActions {
  scan: () => Promise<void>;
  download: (items: { url: string; filename?: string }[]) => Promise<void>;
  control: (action: "pause" | "resume" | "cancel", downloadId: string) => Promise<void>;
  enableDetection: () => Promise<void>;
  /** Opens the current page (or a detected stream) in the app's Media Capture. */
  capture: (url?: string) => Promise<void>;
  reconnect: () => Promise<void>;
  /** Scans every open tab for media. */
  scanAll: () => Promise<void>;
  /** Downloads items from several tabs, into `subfolder` of the default folder if given. */
  downloadAll: (
    items: { url: string; filename?: string; tabId: number }[],
    subfolder?: string,
  ) => Promise<void>;
  saveSettings: (settings: Settings) => Promise<void>;
}

const KIND_LABEL: Record<DetectedMedia["kind"], string> = {
  video: "Video",
  audio: "Audio",
  image: "Image",
  archive: "Archive",
  document: "PDF",
  stream: "Stream",
};

type View = "page" | "tabs";

/** A video (or other file) with the variant that would be downloaded now. */
interface Entry {
  id: string;
  variants: DetectedMedia[];
  chosen: DetectedMedia;
}

export function Popup({ state, actions }: { state: PopupState | null; actions: PopupActions }) {
  const [view, setView] = useState<View>("tabs");
  const [showSettings, setShowSettings] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Qualities picked for single videos: group id → media key of the variant. */
  const [picks, setPicks] = useState<ReadonlyMap<string, string>>(new Map());

  if (!state) {
    return (
      <Shell>
        <p role="status" className="flex items-center gap-2 p-4 text-muted">
          <Loader2 className="size-4 animate-spin" aria-hidden /> Loading…
        </p>
      </Shell>
    );
  }

  const connected = state.status === "connected";
  const canSend = state.status !== "host-missing";

  async function run(fn: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  const quality = state.settings.quality;
  const viewProps: ViewProps = {
    state,
    actions,
    busy,
    canSend,
    run,
    entriesOf: (groups) =>
      groups.flatMap((g) => {
        const chosen = chooseVariant(g, quality, picks.get(g.id));
        return chosen ? [{ ...g, chosen }] : [];
      }),
    pick: (id, variant) => {
      setPicks((p) => new Map(p).set(id, mediaKey(variant.url)));
    },
  };

  return (
    <Shell>
      <header className="border-line flex items-center justify-between gap-2 border-b px-4 py-3">
        <span className="font-semibold">RDownloader</span>
        <span className="flex items-center gap-2">
          <span
            role="status"
            className={`flex items-center gap-1.5 text-xs ${connected ? "text-accent" : "text-muted"}`}
          >
            <span
              aria-hidden
              className={`size-2 rounded-full ${connected ? "bg-accent" : "bg-muted"}`}
            />
            {STATUS_TEXT[state.status]}
          </span>
          <button
            type="button"
            aria-label="Settings"
            aria-expanded={showSettings}
            title="Settings"
            className={`hover:bg-hover hover:text-fg rounded p-1 ${showSettings ? "text-fg" : "text-muted"}`}
            onClick={() => {
              setShowSettings((v) => !v);
            }}
          >
            <SettingsIcon className="size-4" aria-hidden />
          </button>
        </span>
      </header>

      {state.status === "host-missing" ? (
        <Notice>
          The native host isn’t installed, so Chrome can’t reach the app. Run{" "}
          <code>scripts/register-native-host.sh</code> in the RDownloader folder, then reopen this
          popup.
        </Notice>
      ) : null}
      {state.status === "app-offline" ? (
        <Notice
          action={
            <button type="button" className="link" onClick={() => void run(actions.reconnect)}>
              <RefreshCw className="size-3.5" aria-hidden /> Retry
            </button>
          }
        >
          Open RDownloader to send downloads. This popup reconnects on its own when the app starts.
        </Notice>
      ) : null}

      {showSettings ? (
        <SettingsPanel
          settings={state.settings}
          detection={state.detection}
          save={(next) => run(() => actions.saveSettings(next))}
        />
      ) : null}

      <div role="tablist" aria-label="Media source" className="flex gap-1 px-4 pt-3">
        <ViewTab
          selected={view === "page"}
          onClick={() => {
            setView("page");
          }}
        >
          This page
        </ViewTab>
        <ViewTab
          selected={view === "tabs"}
          onClick={() => {
            setView("tabs");
            if (state.detection) void run(actions.scanAll);
          }}
        >
          <Layers className="size-3.5" aria-hidden /> All tabs
        </ViewTab>
        <label className="ml-auto flex items-center gap-1.5 text-xs text-muted">
          Quality
          <select
            aria-label="Preferred video quality"
            title="Used for videos offered in several qualities. If it’s missing, the next lower one is used."
            className="border-line bg-bg text-fg rounded border px-1 py-0.5"
            value={quality}
            onChange={(e) => {
              const next = QUALITIES.find((q) => String(q) === e.target.value);
              if (next === undefined) return;
              setPicks(new Map()); // the new preference applies to every video
              void run(() => actions.saveSettings({ ...state.settings, quality: next }));
            }}
          >
            {QUALITIES.map((q) => (
              <option key={q} value={q}>
                {qualityName(q)}
              </option>
            ))}
          </select>
        </label>
      </div>

      {state.settings.videoOnly ? (
        <p className="px-4 pt-2 text-xs text-muted">
          Showing videos of {state.settings.minVideoMB} MB or more.
        </p>
      ) : null}

      {view === "page" ? <PageView {...viewProps} /> : <TabsView {...viewProps} />}

      {(error ?? state.lastError) ? (
        <p role="alert" className="bg-danger/10 text-danger mx-4 mb-2 rounded px-2 py-1.5 text-xs">
          {error ?? state.lastError}
        </p>
      ) : null}

      <Downloads
        tasks={visibleDownloads(state.downloads)}
        control={(a, id) => run(() => actions.control(a, id))}
      />
    </Shell>
  );
}

interface ViewProps {
  state: PopupState;
  actions: PopupActions;
  busy: boolean;
  canSend: boolean;
  run: (fn: () => Promise<void>) => Promise<void>;
  entriesOf: (groups: MediaGroup[]) => Entry[];
  pick: (id: string, variant: DetectedMedia) => void;
}

function qualityName(quality: Quality): string {
  return quality === "best" ? "Best" : `${String(quality)}p`;
}

function PageView({ state, actions, busy, canSend, run, entriesOf, pick }: ViewProps) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const entries = entriesOf(state.media);
  const downloadable = entries.filter((e) => e.chosen.downloadable);
  const chosen = downloadable.filter((e) => selected.has(e.id));

  return (
    <>
      <section aria-labelledby="media-heading" className="space-y-2 px-4 py-3">
        <div className="flex items-center justify-between">
          <h2 id="media-heading" className="text-xs font-medium tracking-wide text-muted uppercase">
            On this page ({downloadable.length})
          </h2>
          <button
            type="button"
            className="link"
            disabled={busy}
            onClick={() => void run(actions.scan)}
          >
            <Scan className="size-3.5" aria-hidden /> Scan page
          </button>
        </div>

        {!state.detection ? (
          <p className="text-xs text-muted">
            Automatic detection is off.{" "}
            <button
              type="button"
              className="link inline"
              onClick={() => void run(actions.enableDetection)}
            >
              Turn on
            </button>{" "}
            to catch media as pages load (needs access to all sites).
          </p>
        ) : null}

        {entries.length === 0 ? (
          <p className="py-2 text-sm text-muted">No media found yet. Try “Scan page”.</p>
        ) : (
          <MediaList
            items={entries}
            pick={pick}
            selected={selected}
            setSelected={setSelected}
            busy={busy}
            canSend={canSend}
            capture={(url) => run(() => actions.capture(url))}
          />
        )}

        {downloadable.length > 0 ? (
          <div className="flex items-center justify-between gap-2 pt-1">
            <SelectAll all={downloadable} selected={selected} setSelected={setSelected} />
            <button
              type="button"
              className="primary"
              disabled={busy || chosen.length === 0 || !canSend}
              onClick={() =>
                void run(async () => {
                  await actions.download(
                    chosen.map(({ chosen: m }) =>
                      m.filename ? { url: m.url, filename: m.filename } : { url: m.url },
                    ),
                  );
                  setSelected(new Set());
                })
              }
            >
              {busy ? (
                <Loader2 className="size-4 animate-spin" aria-hidden />
              ) : (
                <Download className="size-4" aria-hidden />
              )}
              Download selected ({chosen.length})
            </button>
          </div>
        ) : null}
      </section>

      <div className="px-4 pb-3">
        <button
          type="button"
          className="link"
          disabled={busy || !canSend}
          onClick={() => void run(() => actions.capture())}
        >
          <Clapperboard className="size-3.5" aria-hidden /> Send this page to RDownloader (choose
          quality, audio, subtitles)
        </button>
      </div>
    </>
  );
}

function TabsView({ state, actions, busy, canSend, run, entriesOf, pick }: ViewProps) {
  const [selected, setSelected] = useState<Set<string> | null>(null);
  const [useFolder, setUseFolder] = useState(state.settings.subfolder);
  const [folder, setFolder] = useState(() => defaultBatchFolder(new Date()));

  if (!state.detection) {
    return (
      <section className="space-y-2 px-4 py-3">
        <p className="text-sm">
          To find media in every open tab, RDownloader needs access to all sites.
        </p>
        <button
          type="button"
          className="primary"
          disabled={busy}
          onClick={() =>
            void run(async () => {
              await actions.enableDetection();
              await actions.scanAll();
            })
          }
        >
          Allow and scan all tabs
        </button>
      </section>
    );
  }

  const tabs = state.allTabs.map((g) => ({ ...g, entries: entriesOf(g.media) }));
  const downloadable = tabs
    .flatMap((g) => g.entries.map((e) => ({ ...e, tabId: g.tabId })))
    .filter((e) => e.chosen.downloadable);
  // Everything is selected until the user changes the selection.
  const picked = selected ?? new Set(downloadable.map((e) => e.id));
  const chosen = downloadable.filter((e) => picked.has(e.id));
  const folderName = folder.trim();
  const folderValid = subfolderName.safeParse(folderName).success;

  return (
    <section aria-labelledby="tabs-heading" className="space-y-2 px-4 py-3">
      <div className="flex items-center justify-between">
        <h2 id="tabs-heading" className="text-xs font-medium tracking-wide text-muted uppercase">
          In {state.allTabs.length} {state.allTabs.length === 1 ? "tab" : "tabs"} (
          {downloadable.length})
        </h2>
        <button
          type="button"
          className="link"
          disabled={busy}
          onClick={() => void run(actions.scanAll)}
        >
          <Scan className="size-3.5" aria-hidden /> Scan all tabs
        </button>
      </div>

      {state.allTabs.length === 0 ? (
        <p className="py-2 text-sm text-muted">No media found in open tabs yet.</p>
      ) : (
        <div className="max-h-64 space-y-2 overflow-y-auto">
          {tabs.map((g) => (
            <div key={g.tabId} role="group" aria-label={g.title}>
              <p className="truncate text-xs font-medium text-muted" title={g.title}>
                {g.title}
              </p>
              <MediaList
                items={g.entries}
                pick={pick}
                selected={picked}
                setSelected={(fn) => {
                  setSelected(fn(picked));
                }}
                busy={busy}
                canSend={canSend}
                capture={(url) => run(() => actions.capture(url))}
              />
            </div>
          ))}
        </div>
      )}

      {downloadable.length > 0 ? (
        <div className="space-y-2 pt-1">
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={useFolder}
              onChange={(e) => {
                const subfolder = e.target.checked;
                setUseFolder(subfolder);
                // Remembered for the next time the popup opens.
                void run(() => actions.saveSettings({ ...state.settings, subfolder }));
              }}
            />
            Save in a new subfolder
          </label>
          {useFolder ? (
            <div className="space-y-1 pl-6">
              <input
                type="text"
                aria-label="Subfolder name"
                value={folder}
                maxLength={100}
                onChange={(e) => {
                  setFolder(e.target.value);
                }}
                className="border-line bg-bg w-full rounded border px-2 py-1 text-sm"
              />
              <p className={`text-xs ${folderValid ? "text-muted" : "text-danger"}`}>
                {folderValid
                  ? "Created inside your default download folder."
                  : "Use a plain folder name: no slashes and not starting with a dot."}
              </p>
            </div>
          ) : (
            <p className="pl-6 text-xs text-muted">Files go to your default download folder.</p>
          )}
          <div className="flex items-center justify-between gap-2">
            <SelectAll
              all={downloadable}
              selected={picked}
              setSelected={(fn) => {
                setSelected(fn(picked));
              }}
            />
            <button
              type="button"
              className="primary"
              disabled={busy || chosen.length === 0 || !canSend || (useFolder && !folderValid)}
              onClick={() =>
                void run(async () => {
                  await actions.downloadAll(
                    chosen.map(({ chosen: m, tabId }) =>
                      m.filename
                        ? { url: m.url, filename: m.filename, tabId }
                        : { url: m.url, tabId },
                    ),
                    useFolder ? folderName : undefined,
                  );
                  setSelected(new Set());
                })
              }
            >
              {busy ? (
                <Loader2 className="size-4 animate-spin" aria-hidden />
              ) : (
                <Download className="size-4" aria-hidden />
              )}
              Download {chosen.length === downloadable.length ? "all" : "selected"} ({chosen.length}
              )
            </button>
          </div>
        </div>
      ) : null}
    </section>
  );
}

type SetSelection = (fn: (s: Set<string>) => Set<string>) => void;

function MediaList({
  items,
  pick,
  selected,
  setSelected,
  busy,
  canSend,
  capture,
}: {
  items: Entry[];
  pick: ViewProps["pick"];
  selected: Set<string>;
  setSelected: SetSelection;
  busy: boolean;
  canSend: boolean;
  capture: (url: string) => Promise<void>;
}) {
  function toggle(id: string) {
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }
  return (
    <ul className="max-h-56 space-y-1 overflow-y-auto">
      {items.map(({ id, variants, chosen: m }) => (
        <li
          key={id}
          className={`flex items-center gap-2 rounded px-1.5 py-1 ${m.downloadable ? "hover:bg-hover" : ""}`}
        >
          <label
            className={`flex min-w-0 flex-1 items-center gap-2 ${m.downloadable ? "" : "opacity-60"}`}
          >
            <input
              type="checkbox"
              disabled={!m.downloadable}
              checked={selected.has(id)}
              onChange={() => {
                toggle(id);
              }}
              aria-label={`Select ${m.filename ?? m.url}`}
            />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm" title={m.url}>
                {m.filename ?? m.url}
              </span>
              <span className="block text-xs text-muted">
                {KIND_LABEL[m.kind]}
                {variants.length === 1 && m.height !== null ? ` · ${String(m.height)}p` : ""}
                {m.sizeBytes !== null ? ` · ${formatBytes(m.sizeBytes)}` : ""}
                {m.downloadable ? "" : " · open in the app to choose a format"}
              </span>
            </span>
          </label>
          {variants.length > 1 ? (
            <VariantSelect
              name={m.filename ?? m.url}
              variants={variants}
              chosen={m}
              onPick={(variant) => {
                pick(id, variant);
              }}
            />
          ) : null}
          {m.downloadable ? null : (
            <button
              type="button"
              className="link shrink-0"
              disabled={busy || !canSend}
              onClick={() => void capture(m.url)}
            >
              Open in app
            </button>
          )}
        </li>
      ))}
    </ul>
  );
}

function VariantSelect({
  name,
  variants,
  chosen,
  onPick,
}: {
  name: string;
  variants: DetectedMedia[];
  chosen: DetectedMedia;
  onPick: (variant: DetectedMedia) => void;
}) {
  const labels = variantLabels(variants);
  return (
    <select
      aria-label={`Quality for ${name}`}
      className="border-line bg-bg shrink-0 rounded border px-1 py-0.5 text-xs"
      value={variants.indexOf(chosen)}
      onChange={(e) => {
        const variant = variants[Number(e.target.value)];
        if (variant) onPick(variant);
      }}
    >
      {variants.map((v, i) => (
        <option key={v.url} value={i}>
          {labels[i]}
        </option>
      ))}
    </select>
  );
}

function SelectAll({
  all,
  selected,
  setSelected,
}: {
  all: Entry[];
  selected: Set<string>;
  setSelected: SetSelection;
}) {
  const allChosen = all.every((e) => selected.has(e.id));
  return (
    <button
      type="button"
      className="link"
      onClick={() => {
        setSelected(() => (allChosen ? new Set() : new Set(all.map((e) => e.id))));
      }}
    >
      {allChosen ? "Select none" : "Select all"}
    </button>
  );
}

function SettingsPanel({
  settings,
  detection,
  save,
}: {
  settings: Settings;
  detection: boolean;
  save: (next: Settings) => Promise<void>;
}) {
  const [size, setSize] = useState(String(settings.minVideoMB));
  const parsed = Number(size);
  const sizeValid =
    Number.isInteger(parsed) &&
    parsed >= MIN_VIDEO_MB_LIMIT.min &&
    parsed <= MIN_VIDEO_MB_LIMIT.max;

  function commitSize() {
    if (sizeValid && parsed !== settings.minVideoMB) {
      void save({ ...settings, minVideoMB: parsed });
    }
  }

  return (
    <section aria-label="Detection settings" className="border-line space-y-2 border-b px-4 py-3">
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          checked={settings.videoOnly}
          onChange={(e) => {
            void save({
              ...settings,
              videoOnly: e.target.checked,
              minVideoMB: sizeValid ? parsed : settings.minVideoMB,
            });
          }}
        />
        Only detect videos larger than
      </label>
      <div className="flex items-center gap-2 pl-6 text-sm">
        <input
          type="number"
          aria-label="Minimum video size in MB"
          min={MIN_VIDEO_MB_LIMIT.min}
          max={MIN_VIDEO_MB_LIMIT.max}
          step={1}
          value={size}
          onChange={(e) => {
            setSize(e.target.value);
          }}
          onBlur={commitSize}
          onKeyDown={(e) => {
            if (e.key === "Enter") commitSize();
          }}
          className="border-line bg-bg w-24 rounded border px-2 py-1"
        />
        MB
      </div>
      {!sizeValid ? (
        <p className="text-danger pl-6 text-xs">
          Enter a whole number from {MIN_VIDEO_MB_LIMIT.min} to {MIN_VIDEO_MB_LIMIT.max}.
        </p>
      ) : null}
      {settings.videoOnly ? (
        <p className="pl-6 text-xs text-muted">
          {detection
            ? "Videos whose size can’t be found are hidden. Streams are still shown."
            : "Turn on automatic detection so RDownloader can check video sizes; until then, videos of unknown size are hidden."}
        </p>
      ) : null}
    </section>
  );
}

function ViewTab({
  selected,
  onClick,
  children,
}: {
  selected: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={selected}
      onClick={onClick}
      className={`flex items-center gap-1 rounded px-2.5 py-1 text-xs font-medium ${selected ? "bg-hover text-fg" : "hover:text-fg text-muted"}`}
    >
      {children}
    </button>
  );
}

function Downloads({
  tasks,
  control,
}: {
  tasks: BridgeTask[];
  control: (action: "pause" | "resume" | "cancel", id: string) => Promise<void>;
}) {
  if (tasks.length === 0) return null;
  return (
    <section
      aria-labelledby="downloads-heading"
      className="border-line space-y-2 border-t px-4 py-3"
    >
      <h2 id="downloads-heading" className="text-xs font-medium tracking-wide text-muted uppercase">
        Downloads
      </h2>
      <ul className="space-y-2">
        {tasks.map((t) => {
          const name = t.filename ?? t.url;
          const pct = percent(t);
          return (
            <li key={t.id} className="space-y-1">
              <div className="flex items-center gap-2">
                <span className="min-w-0 flex-1 truncate text-sm" title={t.url}>
                  {name}
                </span>
                {t.status === "downloading" || t.status === "queued" ? (
                  <IconButton label={`Pause ${name}`} onClick={() => void control("pause", t.id)}>
                    <Pause className="size-3.5" />
                  </IconButton>
                ) : null}
                {t.status === "paused" ? (
                  <IconButton label={`Resume ${name}`} onClick={() => void control("resume", t.id)}>
                    <Play className="size-3.5" />
                  </IconButton>
                ) : null}
                {t.status !== "completed" && t.status !== "cancelled" && t.status !== "failed" ? (
                  <IconButton label={`Cancel ${name}`} onClick={() => void control("cancel", t.id)}>
                    <X className="size-3.5" />
                  </IconButton>
                ) : null}
              </div>
              {t.status !== "completed" && t.status !== "cancelled" ? (
                <div
                  role="progressbar"
                  aria-label={`${name} progress`}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={pct}
                  className="bg-hover h-1 overflow-hidden rounded-full"
                >
                  <div
                    className={`h-full rounded-full ${t.status === "failed" ? "bg-danger" : "bg-accent"}`}
                    style={{ width: `${String(pct ?? 0)}%` }}
                  />
                </div>
              ) : null}
              <p className="text-xs text-muted">
                {t.status[0]?.toUpperCase()}
                {t.status.slice(1)}
                {t.totalBytes
                  ? ` · ${formatBytes(t.downloadedBytes)} of ${formatBytes(t.totalBytes)}`
                  : ""}
                {t.status === "downloading" && t.speedBps !== undefined
                  ? ` · ${formatBytes(t.speedBps)}/s`
                  : ""}
                {t.status === "failed" && t.error ? ` · ${t.error.message}` : ""}
              </p>
              {t.status === "failed" && t.pageUrl && isHttpUrl(t.pageUrl) ? (
                <a className="link" href={t.pageUrl} target="_blank" rel="noreferrer">
                  Open source page to download again
                </a>
              ) : null}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function Shell({ children }: { children: React.ReactNode }) {
  return <main className="bg-bg text-fg w-[360px]">{children}</main>;
}

function Notice({ children, action }: { children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <div className="bg-hover mx-4 mt-3 flex items-start gap-2 rounded px-3 py-2 text-xs">
      <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-muted" aria-hidden />
      <p className="flex-1">{children}</p>
      {action}
    </div>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label.split(" ")[0]}
      className="hover:bg-hover hover:text-fg rounded p-1 text-muted"
      onClick={onClick}
    >
      {children}
    </button>
  );
}
