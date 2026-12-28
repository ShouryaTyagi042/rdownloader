import type { BridgeTask } from "@rdownloader/shared";
import {
  AlertTriangle,
  Clapperboard,
  Download,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  Scan,
  X,
} from "lucide-react";
import { useState } from "react";

import type { DetectedMedia } from "@/lib/detect";

import { STATUS_TEXT, formatBytes, percent, visibleDownloads, type PopupState } from "./state";

export interface PopupActions {
  scan: () => Promise<void>;
  download: (items: { url: string; filename?: string }[]) => Promise<void>;
  control: (action: "pause" | "resume" | "cancel", downloadId: string) => Promise<void>;
  enableDetection: () => Promise<void>;
  /** Opens the current page (or a detected stream) in the app's Media Capture. */
  capture: (url?: string) => Promise<void>;
  reconnect: () => Promise<void>;
}

const KIND_LABEL: Record<DetectedMedia["kind"], string> = {
  video: "Video",
  audio: "Audio",
  image: "Image",
  archive: "Archive",
  document: "PDF",
  stream: "Stream",
};

export function Popup({ state, actions }: { state: PopupState | null; actions: PopupActions }) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!state) {
    return (
      <Shell>
        <p role="status" className="flex items-center gap-2 p-4 text-muted">
          <Loader2 className="size-4 animate-spin" aria-hidden /> Loading…
        </p>
      </Shell>
    );
  }

  const downloadable = state.media.filter((m) => m.downloadable);
  const connected = state.status === "connected";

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

  function toggle(url: string) {
    setSelected((s) => {
      const next = new Set(s);
      if (next.has(url)) next.delete(url);
      else next.add(url);
      return next;
    });
  }

  const chosen = downloadable.filter((m) => selected.has(m.url));

  return (
    <Shell>
      <header className="border-line flex items-center justify-between gap-2 border-b px-4 py-3">
        <span className="font-semibold">RDownloader</span>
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

        {state.media.length === 0 ? (
          <p className="py-2 text-sm text-muted">No media found yet. Try “Scan page”.</p>
        ) : (
          <ul className="max-h-56 space-y-1 overflow-y-auto">
            {state.media.map((m) => (
              <li key={m.url}>
                <label
                  className={`flex items-center gap-2 rounded px-1.5 py-1 ${m.downloadable ? "hover:bg-hover" : "opacity-60"}`}
                >
                  <input
                    type="checkbox"
                    disabled={!m.downloadable}
                    checked={selected.has(m.url)}
                    onChange={() => {
                      toggle(m.url);
                    }}
                    aria-label={`Select ${m.filename ?? m.url}`}
                  />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm" title={m.url}>
                      {m.filename ?? m.url}
                    </span>
                    <span className="block text-xs text-muted">
                      {KIND_LABEL[m.kind]}
                      {m.sizeBytes !== null ? ` · ${formatBytes(m.sizeBytes)}` : ""}
                      {m.downloadable ? "" : " · open in the app to choose a format"}
                    </span>
                  </span>
                  {m.downloadable ? null : (
                    <button
                      type="button"
                      className="link shrink-0"
                      disabled={busy || state.status === "host-missing"}
                      onClick={() => void run(() => actions.capture(m.url))}
                    >
                      Open in app
                    </button>
                  )}
                </label>
              </li>
            ))}
          </ul>
        )}

        {downloadable.length > 0 ? (
          <div className="flex items-center justify-between gap-2 pt-1">
            <button
              type="button"
              className="link"
              onClick={() => {
                setSelected(
                  chosen.length === downloadable.length
                    ? new Set()
                    : new Set(downloadable.map((m) => m.url)),
                );
              }}
            >
              {chosen.length === downloadable.length ? "Select none" : "Select all"}
            </button>
            <button
              type="button"
              className="primary"
              disabled={busy || chosen.length === 0 || state.status === "host-missing"}
              onClick={() =>
                void run(async () => {
                  await actions.download(
                    chosen.map((m) =>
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
          disabled={busy || state.status === "host-missing"}
          onClick={() => void run(() => actions.capture())}
        >
          <Clapperboard className="size-3.5" aria-hidden /> Send this page to RDownloader (choose
          quality, audio, subtitles)
        </button>
      </div>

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
