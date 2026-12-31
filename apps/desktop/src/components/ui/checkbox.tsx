import { useEffect, useRef, type ComponentProps } from "react";

import { cn } from "@/lib/utils";

/** Native checkbox that can also show a mixed (some selected) state. */
export function Checkbox({
  indeterminate = false,
  className,
  ...props
}: Omit<ComponentProps<"input">, "type"> & { indeterminate?: boolean }) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = indeterminate;
  }, [indeterminate]);
  return (
    <input
      ref={ref}
      type="checkbox"
      aria-checked={indeterminate ? "mixed" : undefined}
      className={cn("size-4 shrink-0 accent-[var(--color-primary)]", className)}
      {...props}
    />
  );
}
