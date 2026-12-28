import { AlertCircle, Loader2, RotateCw } from "lucide-react";

import { Button } from "@/components/ui/button";

import { useAppInfo } from "./use-app-info";

export function AboutPanel() {
  const state = useAppInfo();

  return (
    <section aria-labelledby="about-heading" className="space-y-3">
      <h2 id="about-heading" className="text-sm font-medium">
        About
      </h2>

      {state.status === "loading" ? (
        <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
          <Loader2 aria-hidden className="size-4 animate-spin" />
          Loading app information…
        </p>
      ) : null}

      {state.status === "error" ? (
        <div role="alert" className="flex items-start gap-3 text-sm">
          <AlertCircle aria-hidden className="mt-0.5 size-4 shrink-0 text-destructive" />
          <div className="space-y-2">
            <p>Couldn’t load app information.</p>
            <p className="selectable font-mono text-xs text-muted-foreground">
              {state.error.message}
            </p>
            <Button variant="outline" size="sm" onClick={state.reload}>
              <RotateCw aria-hidden />
              Try again
            </Button>
          </div>
        </div>
      ) : null}

      {state.status === "ready" ? (
        <dl className="grid max-w-xl grid-cols-[10rem_1fr] gap-x-6 gap-y-2 text-sm">
          <dt className="text-muted-foreground">Version</dt>
          <dd>
            {state.info.name} {state.info.version}
          </dd>
          <dt className="text-muted-foreground">Database schema</dt>
          <dd>v{state.info.schemaVersion}</dd>
          <dt className="text-muted-foreground">Database file</dt>
          <dd className="selectable font-mono text-xs break-all">{state.info.databasePath}</dd>
        </dl>
      ) : null}
    </section>
  );
}
