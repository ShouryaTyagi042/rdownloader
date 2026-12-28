import type { EngineSettings } from "@rdownloader/shared";
import { Check, Loader2 } from "lucide-react";
import { useEffect, useId, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { getEngineSettings, toIpcError, updateEngineSettings } from "@/lib/ipc/commands";
import { useDownloadsStore } from "@/stores/downloads-store";

type NumericField = Exclude<
  keyof EngineSettings,
  "defaultDownloadDir" | "maxOverallDownloadLimitBps"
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
  const health = useDownloadsStore((s) => s.health);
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
      <p className="text-sm text-muted-foreground">
        Engine:{" "}
        <span className="text-foreground">
          {health?.state === "running"
            ? `aria2 ${health.version}`
            : health?.state === "unavailable"
              ? `unavailable — ${health.reason}`
              : (health?.state ?? "unknown")}
        </span>
      </p>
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
