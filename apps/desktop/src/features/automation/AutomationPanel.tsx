import type { AutomationSettings } from "@rdownloader/shared";
import { Check, Loader2 } from "lucide-react";
import { useEffect, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { toIpcError } from "@/lib/ipc/commands";
import { useAutomationStore } from "@/stores/automation-store";

import { RulesPanel } from "./RulesPanel";
import { SchedulesPanel } from "./SchedulesPanel";

const numberClass =
  "h-8 w-20 rounded-md border bg-background px-2 text-sm tabular-nums outline-none focus-visible:border-primary";

/** Settings → Rules & automation. */
export function AutomationPanel() {
  const loadError = useAutomationStore((s) => s.loadError);
  const loaded = useAutomationStore((s) => s.settings !== null);

  useEffect(() => {
    void useAutomationStore.getState().loadConfig();
  }, []);

  if (loadError) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {loadError}
      </p>
    );
  }
  if (!loaded) return <p className="text-sm text-muted-foreground">Loading…</p>;
  return (
    <div className="space-y-6">
      <AutomationSettingsForm />
      <RulesPanel />
      <SchedulesPanel />
    </div>
  );
}

function AutomationSettingsForm() {
  const saved = useAutomationStore((s) => s.settings);
  const [draft, setDraft] = useState<AutomationSettings | null>(saved);
  const [state, setState] = useState<"idle" | "saving" | "saved">("idle");
  const [error, setError] = useState<string | null>(null);
  if (!draft) return null;

  const update = (patch: Partial<AutomationSettings>) => {
    setDraft({ ...draft, ...patch });
    setState("idle");
  };
  const num = (v: string) => {
    const n = Number.parseInt(v, 10);
    return Number.isFinite(n) ? n : 0;
  };

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft) return;
    setState("saving");
    setError(null);
    try {
      await useAutomationStore.getState().saveSettings(draft);
      setState("saved");
    } catch (e) {
      setError(toIpcError(e).message);
      setState("idle");
    }
  }

  const box = (key: keyof AutomationSettings, label: string) => (
    <label className="flex items-center gap-2">
      <input
        type="checkbox"
        className="accent-[var(--color-primary)]"
        checked={draft[key] as boolean}
        onChange={(e) => {
          update({ [key]: e.target.checked });
        }}
      />
      {label}
    </label>
  );

  return (
    <form aria-label="Automation" onSubmit={(e) => void submit(e)} className="space-y-2 text-sm">
      {box("preventDuplicates", "Warn before downloading a link I already have")}
      {box("prioritizeSingleDownloads", "Start single downloads before queued playlist items")}
      {box("pauseWhenOffline", "Pause downloads while offline and resume when the network is back")}
      <div className="flex flex-wrap items-center gap-2">
        {box("autoRetry", "Retry failed downloads automatically, up to")}
        <input
          aria-label="Automatic retries"
          className={numberClass}
          inputMode="numeric"
          value={draft.maxRetries}
          disabled={!draft.autoRetry}
          onChange={(e) => {
            update({ maxRetries: num(e.target.value) });
          }}
        />
        <span>times, waiting</span>
        <input
          aria-label="First retry delay (seconds)"
          className={numberClass}
          inputMode="numeric"
          value={draft.retryBaseSecs}
          disabled={!draft.autoRetry}
          onChange={(e) => {
            update({ retryBaseSecs: num(e.target.value) });
          }}
        />
        <span className="text-muted-foreground">s at first, doubling up to</span>
        <input
          aria-label="Longest retry delay (seconds)"
          className={numberClass}
          inputMode="numeric"
          value={draft.retryMaxSecs}
          disabled={!draft.autoRetry}
          onChange={(e) => {
            update({ retryMaxSecs: num(e.target.value) });
          }}
        />
        <span className="text-muted-foreground">s</span>
      </div>
      <label className="flex flex-wrap items-center gap-2">
        Pause downloads when less than
        <input
          aria-label="Low disk threshold (MB)"
          className={numberClass}
          inputMode="numeric"
          value={draft.lowDiskMib}
          onChange={(e) => {
            update({ lowDiskMib: num(e.target.value) });
          }}
        />
        MB is free on their disk (0 turns this off)
      </label>
      <div className="flex items-center gap-3 pt-1">
        <Button type="submit" size="sm" disabled={state === "saving"}>
          {state === "saving" ? <Loader2 className="animate-spin" /> : null}
          Save automation settings
        </Button>
        {state === "saved" ? (
          <span role="status" className="flex items-center gap-1 text-xs text-muted-foreground">
            <Check aria-hidden className="size-3.5" /> Saved
          </span>
        ) : null}
        {error ? (
          <span role="alert" className="text-xs text-destructive">
            {error}
          </span>
        ) : null}
      </div>
    </form>
  );
}
