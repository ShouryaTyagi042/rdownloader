import type { ReactNode } from "react";

interface ScreenHeaderProps {
  title: string;
  description?: string;
  actions?: ReactNode;
}

export function ScreenHeader({ title, description, actions }: ScreenHeaderProps) {
  return (
    <header className="flex items-start justify-between gap-4 px-8 pt-7 pb-5">
      <div className="space-y-1">
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        {description ? <p className="text-sm text-muted-foreground">{description}</p> : null}
      </div>
      {actions}
    </header>
  );
}
