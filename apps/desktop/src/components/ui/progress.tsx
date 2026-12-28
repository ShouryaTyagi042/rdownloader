import { cn } from "@/lib/utils";

interface ProgressProps {
  /** 0–1, or undefined for an indeterminate bar. */
  value: number | undefined;
  label: string;
  tone?: "default" | "muted" | "error";
  className?: string;
}

export function Progress({ value, label, tone = "default", className }: ProgressProps) {
  const percent = value === undefined ? undefined : Math.round(value * 100);
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className={cn("h-1 w-full overflow-hidden rounded-full bg-muted", className)}
    >
      <div
        className={cn(
          "h-full rounded-full transition-[width] duration-500 ease-out",
          tone === "default" && "bg-primary",
          tone === "muted" && "bg-muted-foreground/50",
          tone === "error" && "bg-destructive",
          value === undefined && "w-1/3 animate-pulse",
        )}
        style={value === undefined ? undefined : { width: `${String(percent)}%` }}
      />
    </div>
  );
}
