const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** 1536 → "1.5 KB". Uses 1024 steps, labelled the way macOS Finder does. */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toFixed(digits)} ${UNITS[unit] ?? "B"}`;
}

export function formatSpeed(bytesPerSecond: number): string {
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** Seconds remaining, or `undefined` when it can't be estimated. */
export function estimateSeconds(
  downloaded: number,
  total: number | null,
  speedBps: number,
): number | undefined {
  if (total === null || speedBps <= 0 || downloaded >= total) return undefined;
  return Math.ceil((total - downloaded) / speedBps);
}

/** 75 → "1m 15s", 3700 → "1h 2m". */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${s % 60}s`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h}h ${m % 60}m`;
  return `${Math.floor(h / 24)}d ${h % 24}h`;
}

/** Progress in [0, 1], or `undefined` when the size is unknown. */
export function progressRatio(downloaded: number, total: number | null): number | undefined {
  if (total === null || total <= 0) return undefined;
  return Math.min(1, Math.max(0, downloaded / total));
}
