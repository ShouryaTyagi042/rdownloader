import { Loader2, Plus } from "lucide-react";
import { useId, useState, type KeyboardEvent, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { toIpcError } from "@/lib/ipc/commands";
import { useDownloadsStore } from "@/stores/downloads-store";

interface AddDownloadFormProps {
  onDone: () => void;
}

const inputClass =
  "h-9 w-full rounded-md border bg-background px-3 text-sm outline-none placeholder:text-muted-foreground/60 focus-visible:border-primary";

/** Inline form for a direct HTTP(S) download. The backend validates everything. */
export function AddDownloadForm({ onDone }: AddDownloadFormProps) {
  const add = useDownloadsStore((s) => s.add);
  const [url, setUrl] = useState("");
  const [filename, setFilename] = useState("");
  const [startPaused, setStartPaused] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ids = { url: useId(), name: useId(), paused: useId(), error: useId() };

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      const trimmed = filename.trim();
      await add({
        url: url.trim(),
        ...(trimmed ? { filename: trimmed } : {}),
        startPaused,
      });
      setUrl("");
      setFilename("");
      onDone();
    } catch (e) {
      setError(toIpcError(e).message);
    } finally {
      setSubmitting(false);
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") onDone();
  }

  return (
    <form
      aria-label="Add download"
      onSubmit={(e) => void submit(e)}
      onKeyDown={onKeyDown}
      className="mx-8 mb-4 space-y-3 rounded-lg border bg-sidebar p-4"
    >
      <div className="grid gap-3 sm:grid-cols-[1fr_14rem]">
        <div className="space-y-1.5">
          <label htmlFor={ids.url} className="text-xs font-medium text-muted-foreground">
            URL
          </label>
          <input
            id={ids.url}
            className={inputClass}
            type="url"
            inputMode="url"
            required
            autoFocus
            placeholder="https://example.com/file.zip"
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
            }}
            aria-invalid={error !== null}
            aria-describedby={error ? ids.error : undefined}
          />
        </div>
        <div className="space-y-1.5">
          <label htmlFor={ids.name} className="text-xs font-medium text-muted-foreground">
            File name <span className="font-normal">(optional)</span>
          </label>
          <input
            id={ids.name}
            className={inputClass}
            placeholder="From the server"
            value={filename}
            onChange={(e) => {
              setFilename(e.target.value);
            }}
          />
        </div>
      </div>
      {error ? (
        <p id={ids.error} role="alert" className="selectable text-xs text-destructive">
          {error}
        </p>
      ) : null}
      <div className="flex items-center justify-between gap-3">
        <label
          htmlFor={ids.paused}
          className="flex items-center gap-2 text-sm text-muted-foreground"
        >
          <input
            id={ids.paused}
            type="checkbox"
            className="size-4 accent-[var(--color-primary)]"
            checked={startPaused}
            onChange={(e) => {
              setStartPaused(e.target.checked);
            }}
          />
          Add paused
        </label>
        <div className="flex gap-2">
          <Button type="button" variant="ghost" size="sm" onClick={onDone}>
            Cancel
          </Button>
          <Button type="submit" size="sm" disabled={submitting || url.trim() === ""}>
            {submitting ? <Loader2 className="animate-spin" /> : <Plus />}
            Add
          </Button>
        </div>
      </div>
    </form>
  );
}
