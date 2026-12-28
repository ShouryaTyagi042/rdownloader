import type { EngineHealth } from "@rdownloader/shared";
import { AlertTriangle, Loader2 } from "lucide-react";

/** Shown above the list only when the engine isn't running normally. */
export function EngineBanner({ health }: { health: EngineHealth | null }) {
  if (health === null || health.state === "running" || health.state === "stopped") return null;

  const { icon, text, tone } =
    health.state === "starting"
      ? { icon: "spin", text: "Starting the download engine…", tone: "muted" }
      : health.state === "restarting"
        ? {
            icon: "spin",
            text: `The download engine stopped and is restarting (attempt ${String(health.attempt)}). Downloads will resume automatically.`,
            tone: "muted",
          }
        : {
            icon: "warn",
            text: `The download engine is unavailable: ${health.reason}`,
            tone: "error",
          };

  return (
    <div
      role={tone === "error" ? "alert" : "status"}
      className={
        tone === "error"
          ? "mx-8 mb-4 flex items-start gap-2 rounded-md bg-destructive/10 px-3 py-2 text-sm text-destructive"
          : "mx-8 mb-4 flex items-center gap-2 rounded-md bg-muted px-3 py-2 text-sm text-muted-foreground"
      }
    >
      {icon === "spin" ? (
        <Loader2 aria-hidden className="size-4 shrink-0 animate-spin" />
      ) : (
        <AlertTriangle aria-hidden className="mt-0.5 size-4 shrink-0" />
      )}
      <span className="selectable">{text}</span>
    </div>
  );
}
