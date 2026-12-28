import type { BandwidthSchedule } from "@rdownloader/shared";
import { Loader2, Pencil, Plus, Trash2 } from "lucide-react";
import { useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { toIpcError } from "@/lib/ipc/commands";
import { cn } from "@/lib/utils";
import { useAutomationStore } from "@/stores/automation-store";

import {
  DAYS,
  describeSchedule,
  emptySchedule,
  minutesToTime,
  timeToMinutes,
} from "./automation-model";

const inputClass =
  "h-8 rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary";

/** Speed limits for time windows (e.g. working hours). */
export function SchedulesPanel() {
  const schedules = useAutomationStore((s) => s.schedules);
  const { saveSchedule, deleteSchedule } = useAutomationStore.getState();
  const [editing, setEditing] = useState<BandwidthSchedule | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function act(run: () => Promise<unknown>) {
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(toIpcError(e).message);
    }
  }

  return (
    <section aria-labelledby="schedules-heading" className="space-y-3">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h3 id="schedules-heading" className="text-sm font-medium">
            Bandwidth schedules
          </h3>
          <p className="text-xs text-muted-foreground">
            Limit the overall speed during certain hours. The tightest active limit applies.
          </p>
        </div>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            setEditing(emptySchedule());
          }}
        >
          <Plus /> New schedule
        </Button>
      </div>
      {schedules.length > 0 ? (
        <ul
          aria-label="Bandwidth schedules"
          className="divide-y divide-border/60 rounded-md border"
        >
          {schedules.map((s) => (
            <li key={s.id} className="flex items-center gap-3 px-3 py-2 text-sm">
              <input
                type="checkbox"
                role="switch"
                aria-label={`Enable ${s.name}`}
                className="accent-[var(--color-primary)]"
                checked={s.enabled}
                onChange={(e) => void act(() => saveSchedule({ ...s, enabled: e.target.checked }))}
              />
              <div className={cn("min-w-0 flex-1", !s.enabled && "opacity-50")}>
                <p className="truncate font-medium">{s.name}</p>
                <p className="truncate text-xs text-muted-foreground">{describeSchedule(s)}</p>
              </div>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Edit ${s.name}`}
                onClick={() => {
                  setEditing(s);
                }}
              >
                <Pencil />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Delete ${s.name}`}
                onClick={() => void act(() => deleteSchedule(s.id))}
              >
                <Trash2 />
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
      {error ? (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      ) : null}
      <Dialog
        open={editing !== null}
        onOpenChange={(open) => {
          if (!open) setEditing(null);
        }}
      >
        <DialogContent aria-describedby={undefined}>
          {editing ? (
            <ScheduleEditor
              initial={editing}
              onDone={() => {
                setEditing(null);
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>
    </section>
  );
}

function ScheduleEditor({ initial, onDone }: { initial: BandwidthSchedule; onDone: () => void }) {
  const [s, setS] = useState(initial);
  const [kib, setKib] = useState(String(Math.round(initial.limitBps / 1024)));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const saveSchedule = useAutomationStore((st) => st.saveSchedule);

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const limit = Number.parseFloat(kib);
    setSaving(true);
    setError(null);
    try {
      await saveSchedule({ ...s, limitBps: Number.isFinite(limit) ? Math.round(limit * 1024) : 0 });
      onDone();
    } catch (e) {
      setError(toIpcError(e).message);
    } finally {
      setSaving(false);
    }
  }

  return (
    <form aria-label="Edit schedule" onSubmit={(e) => void submit(e)} className="space-y-4 text-sm">
      <div className="space-y-1">
        <DialogTitle>{initial.id ? "Edit schedule" : "New schedule"}</DialogTitle>
        <DialogDescription>
          An end time before the start runs past midnight. Times are your computer’s local time.
        </DialogDescription>
      </div>
      <label className="block space-y-1">
        <span className="text-xs text-muted-foreground">Name</span>
        <input
          className={cn(inputClass, "w-full")}
          required
          value={s.name}
          onChange={(e) => {
            setS({ ...s, name: e.target.value });
          }}
        />
      </label>
      <div role="group" aria-label="Days" className="flex gap-1">
        {DAYS.map((d, i) => (
          <button
            key={d}
            type="button"
            aria-pressed={s.days.includes(i)}
            onClick={() => {
              setS({
                ...s,
                days: s.days.includes(i) ? s.days.filter((x) => x !== i) : [...s.days, i],
              });
            }}
            className={cn(
              "h-8 w-11 rounded-md text-xs transition-colors",
              s.days.includes(i)
                ? "bg-primary/15 text-foreground"
                : "text-muted-foreground hover:bg-accent/50",
            )}
          >
            {d}
          </button>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <label className="flex items-center gap-2">
          From
          <input
            type="time"
            aria-label="From"
            className={inputClass}
            value={minutesToTime(s.startMinute)}
            onChange={(e) => {
              setS({ ...s, startMinute: timeToMinutes(e.target.value) });
            }}
          />
        </label>
        <label className="flex items-center gap-2">
          to
          <input
            type="time"
            aria-label="To"
            className={inputClass}
            value={minutesToTime(s.endMinute)}
            onChange={(e) => {
              setS({ ...s, endMinute: timeToMinutes(e.target.value) });
            }}
          />
        </label>
        <label className="flex items-center gap-2">
          limit to
          <input
            aria-label="Limit (KB/s)"
            inputMode="decimal"
            className={cn(inputClass, "w-24")}
            value={kib}
            onChange={(e) => {
              setKib(e.target.value);
            }}
          />
          KB/s
        </label>
      </div>
      {error ? (
        <p role="alert" className="selectable text-xs text-destructive">
          {error}
        </p>
      ) : null}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={saving}>
          {saving ? <Loader2 className="animate-spin" /> : null}
          Save schedule
        </Button>
      </div>
    </form>
  );
}
