import { Gauge, HardDrive, LifeBuoy, WifiOff, X } from "lucide-react";
import { useEffect, type ReactNode } from "react";

import { formatBytes, formatSpeed } from "@/lib/format";
import { useAutomationStore } from "@/stores/automation-store";

/** What automation is doing: offline, low disk, bandwidth schedule, crash recovery. */
export function AutomationBanner() {
  const status = useAutomationStore((s) => s.status);
  const dismissed = useAutomationStore((s) => s.recoveryDismissed);
  const { init, dismissRecovery } = useAutomationStore.getState();

  useEffect(() => {
    void init();
  }, [init]);

  if (!status) return null;
  return (
    <div className="space-y-2 px-8 pb-4 empty:hidden">
      {!status.online ? (
        <Notice icon={<WifiOff aria-hidden className="size-4" />} tone="warn">
          You’re offline. Downloads are paused and resume on their own when the network is back.
        </Notice>
      ) : null}
      {status.lowDisk.map((w) => (
        <Notice key={w.path} icon={<HardDrive aria-hidden className="size-4" />} tone="warn">
          Low disk space: {formatBytes(w.freeBytes)} free for{" "}
          <span className="selectable">{w.path}</span>. Downloads there are paused until at least{" "}
          {formatBytes(w.thresholdBytes)} is free.
        </Notice>
      ))}
      {status.scheduleLimitBps !== null ? (
        <Notice icon={<Gauge aria-hidden className="size-4" />}>
          Speed limited to {formatSpeed(status.scheduleLimitBps)} by “{status.activeSchedule}”.
        </Notice>
      ) : null}
      {status.recoveredAfterCrash && !dismissed ? (
        <Notice icon={<LifeBuoy aria-hidden className="size-4" />} onDismiss={dismissRecovery}>
          RDownloader didn’t close properly last time.{" "}
          {status.recoveredDownloads > 0
            ? `${String(status.recoveredDownloads)} unfinished ${status.recoveredDownloads === 1 ? "download was" : "downloads were"} resumed.`
            : "Your downloads were checked and restored."}
        </Notice>
      ) : null}
    </div>
  );
}

function Notice({
  icon,
  tone = "muted",
  onDismiss,
  children,
}: {
  icon: ReactNode;
  tone?: "muted" | "warn";
  onDismiss?: () => void;
  children: ReactNode;
}) {
  return (
    <div
      role="status"
      className={
        tone === "warn"
          ? "flex items-start gap-2 rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive"
          : "flex items-start gap-2 rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground"
      }
    >
      <span className="mt-0.5 shrink-0">{icon}</span>
      <span className="flex-1">{children}</span>
      {onDismiss ? (
        <button
          type="button"
          aria-label="Dismiss"
          onClick={onDismiss}
          className="shrink-0 rounded p-0.5 hover:bg-accent"
        >
          <X aria-hidden className="size-3.5" />
        </button>
      ) : null}
    </div>
  );
}
