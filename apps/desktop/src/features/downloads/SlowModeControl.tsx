import { Turtle } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { formatSpeed } from "@/lib/format";
import { toIpcError } from "@/lib/ipc/commands";
import { useDownloadsStore } from "@/stores/downloads-store";

const KIB = 1024;
const LIMITS = [256 * KIB, 512 * KIB, 1024 * KIB, 2048 * KIB, 5120 * KIB, 10240 * KIB];

/** Switches slow mode, which caps the total speed so browsing stays quick. */
export function SlowModeControl({ onError }: { onError: (message: string | null) => void }) {
  const slowMode = useDownloadsStore((s) => s.slowMode);
  const setSlowMode = useDownloadsStore((s) => s.setSlowMode);
  const [busy, setBusy] = useState(false);
  if (!slowMode) return null;

  const { enabled, limitBps } = slowMode;
  const limits = LIMITS.includes(limitBps) ? LIMITS : [...LIMITS, limitBps].sort((a, b) => a - b);

  async function save(next: { enabled: boolean; limitBps: number }) {
    setBusy(true);
    onError(null);
    try {
      await setSlowMode(next);
    } catch (e) {
      onError(toIpcError(e).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center gap-1">
      <Button
        variant={enabled ? "outline" : "ghost"}
        size="sm"
        aria-pressed={enabled}
        disabled={busy}
        title="Limit the total download speed so browsing stays quick"
        onClick={() => void save({ enabled: !enabled, limitBps })}
      >
        <Turtle />
        Slow mode
      </Button>
      {enabled ? (
        <select
          aria-label="Slow mode speed limit"
          className="h-8 rounded-md border bg-background px-1.5 text-xs outline-none focus-visible:border-primary"
          value={limitBps}
          disabled={busy}
          onChange={(e) => void save({ enabled, limitBps: Number(e.target.value) })}
        >
          {limits.map((l) => (
            <option key={l} value={l}>
              {formatSpeed(l)}
            </option>
          ))}
        </select>
      ) : null}
    </div>
  );
}
