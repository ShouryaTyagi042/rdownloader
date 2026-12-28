import type { DuplicateInfo } from "@rdownloader/shared";
import { FolderOpen, Info, Loader2, Plus, Trash2 } from "lucide-react";
import { useId, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { toIpcError } from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { cn } from "@/lib/utils";
import { useDownloadsStore } from "@/stores/downloads-store";

import {
  CHECKSUM_ALGORITHMS,
  buildRequest,
  defaultStartAt,
  emptyForm,
  isSensitiveHeader,
  type AddFormValues,
  type StartMode,
} from "./add-request";

const inputClass =
  "h-9 w-full rounded-md border bg-background px-3 text-sm outline-none placeholder:text-muted-foreground/60 focus-visible:border-primary";

const MODES: readonly { key: StartMode; label: string; hint: string }[] = [
  { key: "now", label: "Start now", hint: "Jumps to the front of the queue" },
  { key: "queue", label: "Add to queue", hint: "Starts when a slot is free" },
  { key: "later", label: "Start later", hint: "At a time you choose" },
  { key: "paused", label: "Add paused", hint: "Waits until you resume it" },
];

interface AddDownloadDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function AddDownloadDialog({ open, onOpenChange }: AddDownloadDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent aria-describedby={undefined}>
        {/* Remount on each open so the form starts empty. */}
        {open ? (
          <AddDownloadForm
            onDone={() => {
              onOpenChange(false);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

function AddDownloadForm({ onDone }: { onDone: () => void }) {
  const add = useDownloadsStore((s) => s.add);
  const [values, setValues] = useState<AddFormValues>(emptyForm);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [duplicate, setDuplicate] = useState<DuplicateInfo | null>(null);
  const [nextKey, setNextKey] = useState(1);
  const id = useId();
  const set = (patch: Partial<AddFormValues>) => {
    setValues((v) => ({ ...v, ...patch }));
  };
  const hasSensitive = values.headers.some((h) => isSensitiveHeader(h.name));

  async function send(allowDuplicate: boolean) {
    setSubmitting(true);
    setError(null);
    setDuplicate(null);
    try {
      await add({ ...buildRequest(values), ...(allowDuplicate ? { allowDuplicate: true } : {}) });
      onDone();
    } catch (e) {
      const err = toIpcError(e);
      if (err.code === "DUPLICATE" && err.duplicate) setDuplicate(err.duplicate);
      else setError(err.message);
    } finally {
      setSubmitting(false);
    }
  }

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    await send(false);
  }

  async function browse() {
    try {
      const folder = await pickFolder(
        "Choose a download folder",
        values.destinationDir || undefined,
      );
      if (folder) set({ destinationDir: folder });
    } catch (e) {
      setError(toIpcError(e).message);
    }
  }

  return (
    <form aria-label="Add download" onSubmit={(e) => void submit(e)} className="space-y-5">
      <div className="space-y-1">
        <DialogTitle>Add download</DialogTitle>
        <DialogDescription>Direct HTTP or HTTPS link.</DialogDescription>
      </div>

      <Field label="URL" htmlFor={`${id}-url`}>
        <input
          id={`${id}-url`}
          className={inputClass}
          type="url"
          inputMode="url"
          required
          autoFocus
          placeholder="https://example.com/file.zip"
          value={values.url}
          onChange={(e) => {
            set({ url: e.target.value });
          }}
        />
      </Field>

      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="File name" optional htmlFor={`${id}-name`}>
          <input
            id={`${id}-name`}
            className={inputClass}
            placeholder="From the server"
            value={values.filename}
            onChange={(e) => {
              set({ filename: e.target.value });
            }}
          />
        </Field>
        <Field label="Save to" optional htmlFor={`${id}-dest`}>
          <div className="flex gap-2">
            <input
              id={`${id}-dest`}
              className={cn(inputClass, "min-w-0")}
              placeholder="Default folder"
              value={values.destinationDir}
              onChange={(e) => {
                set({ destinationDir: e.target.value });
              }}
            />
            <Button
              type="button"
              variant="outline"
              size="icon"
              aria-label="Choose folder"
              title="Choose folder"
              onClick={() => void browse()}
            >
              <FolderOpen />
            </Button>
          </div>
        </Field>
      </div>

      <fieldset className="space-y-2">
        <legend className="mb-2 text-xs font-medium text-muted-foreground">When</legend>
        <div className="grid gap-2 sm:grid-cols-4">
          {MODES.map((mode) => (
            <label
              key={mode.key}
              className={cn(
                "cursor-pointer rounded-md border px-3 py-2 text-sm transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-ring",
                values.mode === mode.key ? "border-primary bg-primary/10" : "hover:bg-accent/50",
              )}
            >
              <input
                type="radio"
                name={`${id}-mode`}
                className="sr-only"
                checked={values.mode === mode.key}
                onChange={() => {
                  set({
                    mode: mode.key,
                    ...(mode.key === "later" && !values.startAt
                      ? { startAt: defaultStartAt() }
                      : {}),
                  });
                }}
              />
              <span className="block font-medium">{mode.label}</span>
              <span className="block text-xs text-muted-foreground">{mode.hint}</span>
            </label>
          ))}
        </div>
        {values.mode === "later" ? (
          <label className="flex items-center gap-2 pt-1 text-sm">
            <span className="text-muted-foreground">Start at</span>
            <input
              type="datetime-local"
              required
              aria-label="Start at"
              className={cn(inputClass, "w-56")}
              value={values.startAt}
              onChange={(e) => {
                set({ startAt: e.target.value });
              }}
            />
          </label>
        ) : null}
      </fieldset>

      <details className="group space-y-3 rounded-md border px-3 py-2">
        <summary className="cursor-pointer text-sm font-medium text-muted-foreground select-none">
          HTTP headers and advanced options
        </summary>

        <div className="space-y-2 pt-3">
          <p className="text-xs font-medium text-muted-foreground">HTTP headers</p>
          {values.headers.map((header, index) => (
            <div key={header.key} className="flex gap-2">
              <input
                aria-label={`Header ${String(index + 1)} name`}
                className={cn(inputClass, "w-40")}
                placeholder="Referer"
                value={header.name}
                onChange={(e) => {
                  set({
                    headers: values.headers.map((h) =>
                      h.key === header.key ? { ...h, name: e.target.value } : h,
                    ),
                  });
                }}
              />
              <input
                aria-label={`Header ${String(index + 1)} value`}
                className={cn(inputClass, "min-w-0 flex-1")}
                placeholder="https://example.com/"
                value={header.value}
                onChange={(e) => {
                  set({
                    headers: values.headers.map((h) =>
                      h.key === header.key ? { ...h, value: e.target.value } : h,
                    ),
                  });
                }}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon"
                aria-label={`Remove header ${String(index + 1)}`}
                onClick={() => {
                  set({ headers: values.headers.filter((h) => h.key !== header.key) });
                }}
              >
                <Trash2 />
              </Button>
            </div>
          ))}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => {
              set({ headers: [...values.headers, { key: nextKey, name: "", value: "" }] });
              setNextKey((k) => k + 1);
            }}
          >
            <Plus /> Add header
          </Button>
          {hasSensitive ? (
            <p role="note" className="flex items-start gap-2 text-xs text-muted-foreground">
              <Info aria-hidden className="mt-0.5 size-3.5 shrink-0" />
              Sign-in headers are kept in memory only and never saved. If the app restarts, this
              download comes back paused.
            </p>
          ) : null}
        </div>

        <div className="grid gap-4 pt-2 sm:grid-cols-[8rem_1fr]">
          <Field label="Checksum" optional htmlFor={`${id}-algo`}>
            <select
              id={`${id}-algo`}
              className={inputClass}
              value={values.checksumAlgorithm}
              onChange={(e) => {
                const algorithm = CHECKSUM_ALGORITHMS.find((a) => a === e.target.value);
                if (algorithm) set({ checksumAlgorithm: algorithm });
              }}
            >
              {CHECKSUM_ALGORITHMS.map((a) => (
                <option key={a} value={a}>
                  {a.toUpperCase()}
                </option>
              ))}
            </select>
          </Field>
          <Field label="Expected digest" optional htmlFor={`${id}-digest`}>
            <input
              id={`${id}-digest`}
              className={cn(inputClass, "font-mono text-xs")}
              placeholder="Hex digest from the publisher"
              value={values.checksumDigest}
              onChange={(e) => {
                set({ checksumDigest: e.target.value });
              }}
            />
          </Field>
        </div>

        <div className="grid gap-4 pb-2 sm:grid-cols-2">
          <Field label="Connections" optional htmlFor={`${id}-conn`}>
            <input
              id={`${id}-conn`}
              type="number"
              min={1}
              max={16}
              className={inputClass}
              placeholder="From settings"
              value={values.connections}
              onChange={(e) => {
                set({ connections: e.target.value });
              }}
            />
          </Field>
          <Field label="Speed limit (KiB/s)" optional htmlFor={`${id}-limit`}>
            <input
              id={`${id}-limit`}
              type="number"
              min={0}
              className={inputClass}
              placeholder="Unlimited"
              value={values.speedLimitKib}
              onChange={(e) => {
                set({ speedLimitKib: e.target.value });
              }}
            />
          </Field>
        </div>
      </details>

      {error ? (
        <p role="alert" className="selectable text-sm text-destructive">
          {error}
        </p>
      ) : null}
      {duplicate ? (
        <div role="alert" className="flex items-center gap-3 rounded-md bg-muted px-3 py-2 text-sm">
          <span className="selectable flex-1">{duplicate.message}</span>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={submitting}
            onClick={() => void send(true)}
          >
            Download anyway
          </Button>
        </div>
      ) : null}

      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={submitting || values.url.trim() === ""}>
          {submitting ? <Loader2 className="animate-spin" /> : <Plus />}
          Add download
        </Button>
      </div>
    </form>
  );
}

function Field({
  label,
  optional = false,
  htmlFor,
  children,
}: {
  label: string;
  optional?: boolean;
  htmlFor: string;
  children: React.ReactNode;
}) {
  return (
    <div className="space-y-1.5">
      <label htmlFor={htmlFor} className="text-xs font-medium text-muted-foreground">
        {label} {optional ? <span className="font-normal">(optional)</span> : null}
      </label>
      {children}
    </div>
  );
}
