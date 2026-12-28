import type { EngineSettings } from "@rdownloader/shared";
import { Check, FolderOpen, Loader2, RotateCcw } from "lucide-react";
import { useEffect, useId, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { getEngineSettings, toIpcError, updateEngineSettings } from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { useDownloadsStore } from "@/stores/downloads-store";

type NumericField = Exclude<
  keyof EngineSettings,
  "defaultDownloadDir" | "maxOverallDownloadLimitBps" | "resumeOnStartup"
>;

const FIELDS: readonly {
  key: NumericField;
  label: string;
  min: number;
  max: number;
  hint: string;
}[] = [
  {
    key: "maxConcurrentDownloads",
    label: "Simultaneous downloads",
    min: 1,
    max: 20,
    hint: "Others wait in the queue.",
  },
  {
    key: "connectionsPerDownload",
    label: "Connections per download",
    min: 1,
    max: 16,
    hint: "Segments fetched in parallel.",
  },
  {
    key: "maxConnectionsPerServer",
    label: "Connections per server",
    min: 1,
    max: 16,
    hint: "Upper limit per host.",
  },
  {
    key: "minSplitSizeMib",
    label: "Minimum segment size (MiB)",
    min: 1,
    max: 1024,
    hint: "Smaller files use fewer connections.",
  },
  { key: "maxTries", label: "Attempts per download", min: 0, max: 100, hint: "0 retries forever." },
  { key: "retryWaitSecs", label: "Seconds between attempts", min: 0, max: 600, hint: "" },
];

type FormState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; settings: EngineSettings };

const inputClass =
  "h-8 w-24 rounded-md border bg-background px-2 text-sm tabular-nums outline-none focus-visible:border-primary";

export function EngineSettingsForm() {
  const [state, setState] = useState<FormState>({ status: "loading" });
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const setStoreSettings = useDownloadsStore((s) => s.setEngineSettings);
  const baseId = useId();

  useEffect(() => {
    let cancelled = false;
    getEngineSettings().then(
      (settings) => {
        if (!cancelled) setState({ status: "ready", settings });
      },
      (e: unknown) => {
        if (!cancelled) setState({ status: "error", message: toIpcError(e).message });
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  if (state.status === "loading") {
    return (
      <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
        <Loader2 aria-hidden className="size-4 animate-spin" /> Loading engine settings…
      </p>
    );
  }
  if (state.status === "error") {
    return (
      <p role="alert" className="text-sm text-destructive">
        Couldn’t load engine settings: {state.message}
      </p>
    );
  }

  const { settings } = state;
  const update = (patch: Partial<EngineSettings>) => {
    setSaved(false);
    setState({ status: "ready", settings: { ...settings, ...patch } });
  };

  async function save(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setError(null);
    try {
      const stored = await updateEngineSettings(settings);
      setState({ status: "ready", settings: stored });
      setStoreSettings(stored);
      setSaved(true);
    } catch (e) {
      setError(toIpcError(e).message);
    } finally {
      setSaving(false);
    }
  }

  const limitKiB = Math.round(settings.maxOverallDownloadLimitBps / 1024);

  return (
    <form
      aria-label="Download engine settings"
      onSubmit={(e) => void save(e)}
      className="space-y-4"
    >
      <EngineStatus />

      <div className="max-w-xl space-y-1.5">
        <label htmlFor={`${baseId}-dir`} className="text-sm">
          Download folder
          <span className="block text-xs text-muted-foreground">
            Used when a download doesn’t name one. Empty means your Downloads folder.
          </span>
        </label>
        <div className="flex gap-2">
          <input
            id={`${baseId}-dir`}
            className="h-8 min-w-0 flex-1 rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary"
            placeholder="~/Downloads"
            value={settings.defaultDownloadDir ?? ""}
            onChange={(e) => {
              update({ defaultDownloadDir: e.target.value.trim() === "" ? null : e.target.value });
            }}
          />
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => {
              void pickFolder(
                "Default download folder",
                settings.defaultDownloadDir ?? undefined,
              ).then(
                (folder) => {
                  if (folder) update({ defaultDownloadDir: folder });
                },
                (e: unknown) => {
                  setError(toIpcError(e).message);
                },
              );
            }}
          >
            <FolderOpen /> Choose…
          </Button>
          {settings.defaultDownloadDir ? (
            <Button
              type="button"
              variant="ghost"
              size="icon"
              aria-label="Use the Downloads folder"
              title="Use the Downloads folder"
              onClick={() => {
                update({ defaultDownloadDir: null });
              }}
            >
              <RotateCcw />
            </Button>
          ) : null}
        </div>
      </div>

      <label className="flex max-w-xl items-start gap-3 text-sm">
        <input
          type="checkbox"
          className="mt-0.5 size-4 accent-[var(--color-primary)]"
          checked={settings.resumeOnStartup}
          onChange={(e) => {
            update({ resumeOnStartup: e.target.checked });
          }}
        />
        <span>
          Resume unfinished downloads when RDownloader opens
          <span className="block text-xs text-muted-foreground">
            When off, they wait paused until you resume them.
          </span>
        </span>
      </label>
      <div className="grid max-w-xl gap-x-6 gap-y-3 sm:grid-cols-[1fr_auto]">
        {FIELDS.map((field) => {
          const id = `${baseId}-${field.key}`;
          return (
            <div key={field.key} className="contents">
              <label htmlFor={id} className="text-sm">
                {field.label}
                {field.hint ? (
                  <span className="block text-xs text-muted-foreground">{field.hint}</span>
                ) : null}
              </label>
              <input
                id={id}
                type="number"
                className={inputClass}
                min={field.min}
                max={field.max}
                required
                value={settings[field.key]}
                onChange={(e) => {
                  update({ [field.key]: e.target.valueAsNumber });
                }}
              />
            </div>
          );
        })}
        <label htmlFor={`${baseId}-limit`} className="text-sm">
          Speed limit (KiB/s)
          <span className="block text-xs text-muted-foreground">0 means unlimited.</span>
        </label>
        <input
          id={`${baseId}-limit`}
          type="number"
          className={inputClass}
          min={0}
          required
          value={limitKiB}
          onChange={(e) => {
            update({ maxOverallDownloadLimitBps: Math.max(0, e.target.valueAsNumber || 0) * 1024 });
          }}
        />
      </div>
      {error ? (
        <p role="alert" className="selectable text-sm text-destructive">
          {error}
        </p>
      ) : null}
      <Button type="submit" size="sm" disabled={saving}>
        {saving ? <Loader2 className="animate-spin" /> : saved ? <Check /> : null}
        {saved ? "Saved" : "Save engine settings"}
      </Button>
    </form>
  );
}

/** Engine health in plain words, with the reason when something is wrong. */
function EngineStatus() {
  const health = useDownloadsStore((s) => s.health);
  const stats = useDownloadsStore((s) => s.stats);
  let text: string;
  let tone = "text-foreground";
  switch (health?.state) {
    case "running":
      text = `Running · aria2 ${health.version}`;
      break;
    case "starting":
      text = "Starting…";
      break;
    case "restarting":
      text = `Restarting (attempt ${String(health.attempt)}): ${health.reason}`;
      tone = "text-destructive";
      break;
    case "unavailable":
      text = `Unavailable: ${health.reason}`;
      tone = "text-destructive";
      break;
    case "stopped":
      text = "Stopped";
      break;
    case undefined:
      text = "Unknown";
  }
  return (
    <dl className="grid max-w-xl grid-cols-[10rem_1fr] gap-x-6 gap-y-1 text-sm">
      <dt className="text-muted-foreground">Engine status</dt>
      <dd className={`selectable ${tone}`}>{text}</dd>
      {stats ? (
        <>
          <dt className="text-muted-foreground">Right now</dt>
          <dd className="tabular-nums">
            {stats.active} active · {stats.waiting} waiting · {stats.stopped} finished in this
            session
          </dd>
        </>
      ) : null}
    </dl>
  );
}
