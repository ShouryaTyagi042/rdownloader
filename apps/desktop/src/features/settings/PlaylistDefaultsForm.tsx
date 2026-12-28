import type { PlaylistDefaults, QualityProfile } from "@rdownloader/shared";
import { Check, Loader2 } from "lucide-react";
import { useEffect, useId, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { PROFILES, templateError } from "@/features/capture/playlist-model";
import { toIpcError } from "@/lib/ipc/commands";
import { cn } from "@/lib/utils";
import { usePlaylistStore } from "@/stores/playlist-store";

const inputClass =
  "h-8 rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary";

/** Defaults for playlist batches: quality, file names, folder and skipping. */
export function PlaylistDefaultsForm() {
  const saved = usePlaylistStore((s) => s.defaults);
  // Unsaved edits; `null` shows the saved values.
  const [edits, setEdits] = useState<PlaylistDefaults | null>(null);
  const draft = edits ?? saved;
  const [state, setState] = useState<"idle" | "saving" | "saved">("idle");
  const [saveError, setSaveError] = useState<string | null>(null);
  const ids = { profile: useId(), template: useId(), hint: useId() };

  useEffect(() => {
    if (!saved) void usePlaylistStore.getState().loadDefaults();
  }, [saved]);

  if (!draft) {
    return <p className="text-sm text-muted-foreground">Loading…</p>;
  }
  const error = templateError(draft.nameTemplate);
  const update = (patch: Partial<PlaylistDefaults>) => {
    setEdits({ ...draft, ...patch });
    setState("idle");
  };

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || error) return;
    setState("saving");
    setSaveError(null);
    try {
      await usePlaylistStore.getState().saveDefaults(draft);
      setEdits(null);
      setState("saved");
    } catch (e) {
      setSaveError(toIpcError(e).message);
      setState("idle");
    }
  }

  return (
    <form
      aria-label="Playlist defaults"
      onSubmit={(e) => void submit(e)}
      className="grid grid-cols-[12rem_1fr] items-center gap-x-4 gap-y-3 text-sm"
    >
      <label htmlFor={ids.profile}>Default quality</label>
      <select
        id={ids.profile}
        value={draft.profile}
        onChange={(e) => {
          update({ profile: e.target.value as QualityProfile });
        }}
        className={cn(inputClass, "w-56")}
      >
        {PROFILES.map((p) => (
          <option key={p.key} value={p.key}>
            {p.label}
          </option>
        ))}
      </select>

      <label htmlFor={ids.template}>File name template</label>
      <div className="space-y-1">
        <input
          id={ids.template}
          value={draft.nameTemplate}
          aria-invalid={error !== null}
          aria-describedby={ids.hint}
          onChange={(e) => {
            update({ nameTemplate: e.target.value });
          }}
          className={cn(inputClass, "w-64 font-mono text-xs", error && "border-destructive")}
        />
        <p
          id={ids.hint}
          className={cn("text-xs", error ? "text-destructive" : "text-muted-foreground")}
        >
          {error ??
            "Placeholders: {index}, {title}, {id}, {playlist}. The extension is added for you."}
        </p>
      </div>

      <span />
      <div className="space-y-1">
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            className="accent-[var(--color-primary)]"
            checked={draft.subfolder}
            onChange={(e) => {
              update({ subfolder: e.target.checked });
            }}
          />
          Save each playlist in its own folder
        </label>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            className="accent-[var(--color-primary)]"
            checked={draft.skipExisting}
            onChange={(e) => {
              update({ skipExisting: e.target.checked });
            }}
          />
          Skip items already downloaded or in progress
        </label>
      </div>

      <span />
      <div className="flex items-center gap-3">
        <Button type="submit" size="sm" disabled={error !== null || state === "saving"}>
          {state === "saving" ? <Loader2 className="animate-spin" /> : null}
          Save playlist defaults
        </Button>
        {state === "saved" ? (
          <span role="status" className="flex items-center gap-1 text-xs text-muted-foreground">
            <Check aria-hidden className="size-3.5" /> Saved
          </span>
        ) : null}
        {saveError ? (
          <span role="alert" className="text-xs text-destructive">
            {saveError}
          </span>
        ) : null}
      </div>
    </form>
  );
}
