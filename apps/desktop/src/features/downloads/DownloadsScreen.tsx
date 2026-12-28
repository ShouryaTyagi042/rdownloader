import { AlertCircle, Download, Loader2, Plus } from "lucide-react";
import { useState } from "react";

import { EmptyState } from "@/components/EmptyState";
import { ScreenHeader } from "@/components/ScreenHeader";
import { Button } from "@/components/ui/button";
import { formatSpeed } from "@/lib/format";
import { useDownloadsStore } from "@/stores/downloads-store";

import { AddDownloadForm } from "./AddDownloadForm";
import { DownloadRow } from "./DownloadRow";
import { EngineBanner } from "./EngineBanner";
import { groupOf } from "./model";

export function DownloadsScreen() {
  const downloads = useDownloadsStore((s) => s.downloads);
  const stats = useDownloadsStore((s) => s.stats);
  const health = useDownloadsStore((s) => s.health);
  const load = useDownloadsStore((s) => s.load);
  const run = useDownloadsStore((s) => s.run);
  const [adding, setAdding] = useState(false);

  const tasks = downloads.order.flatMap((id) => {
    const task = downloads.byId[id];
    return task ? [task] : [];
  });
  const active = tasks.filter((t) => groupOf(t) === "active");
  const finished = tasks.filter((t) => groupOf(t) === "finished");
  const transferring = tasks.filter((t) => t.status === "downloading").length;

  const summary =
    transferring > 0 && stats
      ? `${String(transferring)} downloading · ${formatSpeed(stats.downloadSpeedBps)}`
      : "Active, queued and finished downloads.";

  return (
    <>
      <ScreenHeader
        title="Downloads"
        description={summary}
        actions={
          adding ? null : (
            <Button
              size="sm"
              onClick={() => {
                setAdding(true);
              }}
            >
              <Plus />
              Add download
            </Button>
          )
        }
      />
      <EngineBanner health={health} />
      {adding ? (
        <AddDownloadForm
          onDone={() => {
            setAdding(false);
          }}
        />
      ) : null}

      {load.status === "loading" || load.status === "idle" ? (
        <p role="status" className="flex items-center gap-2 px-8 text-sm text-muted-foreground">
          <Loader2 aria-hidden className="size-4 animate-spin" />
          Loading downloads…
        </p>
      ) : load.status === "error" ? (
        <div role="alert" className="flex items-start gap-2 px-8 text-sm text-destructive">
          <AlertCircle aria-hidden className="mt-0.5 size-4" />
          <span className="selectable">Couldn’t load downloads: {load.message}</span>
        </div>
      ) : tasks.length === 0 ? (
        <EmptyState
          icon={Download}
          title="No downloads yet"
          description="Add a direct HTTP or HTTPS link to start downloading."
        />
      ) : (
        <div className="pb-8">
          <Section title="In progress" tasks={active} onAction={run} />
          <Section title="Finished" tasks={finished} onAction={run} />
        </div>
      )}
    </>
  );
}

function Section({
  title,
  tasks,
  onAction,
}: {
  title: string;
  tasks: Parameters<typeof DownloadRow>[0]["task"][];
  onAction: Parameters<typeof DownloadRow>[0]["onAction"];
}) {
  if (tasks.length === 0) return null;
  return (
    <section aria-label={title} className="mb-4">
      <h2 className="px-8 pb-1 text-xs font-medium tracking-wide text-muted-foreground uppercase">
        {title} <span className="tabular-nums">({tasks.length})</span>
      </h2>
      <ul>
        {tasks.map((task) => (
          <DownloadRow key={task.id} task={task} onAction={onAction} />
        ))}
      </ul>
    </section>
  );
}
