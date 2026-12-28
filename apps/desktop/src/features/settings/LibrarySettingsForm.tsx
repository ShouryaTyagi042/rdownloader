import type { Category, LibrarySettings } from "@rdownloader/shared";
import { Check, FolderOpen, Loader2, X } from "lucide-react";
import { useEffect, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { CATEGORIES, CATEGORY_LABEL } from "@/features/library/library-model";
import { getLibrarySettings, toIpcError, updateLibrarySettings } from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";

/** Organise-by-category: a folder per category, applied to new downloads. */
export function LibrarySettingsForm() {
  const [draft, setDraft] = useState<LibrarySettings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [state, setState] = useState<"idle" | "saving" | "saved">("idle");
  const [saveError, setSaveError] = useState<string | null>(null);

  useEffect(() => {
    getLibrarySettings().then(setDraft, (e: unknown) => {
      setLoadError(toIpcError(e).message);
    });
  }, []);

  if (loadError) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {loadError}
      </p>
    );
  }
  if (!draft) return <p className="text-sm text-muted-foreground">Loading…</p>;

  const update = (next: LibrarySettings) => {
    setDraft(next);
    setState("idle");
  };
  const setFolder = (category: Category, folder: string | null) => {
    const folders = Object.fromEntries(
      Object.entries({ ...draft.folders, [category]: folder }).filter(([, f]) => f),
    ) as LibrarySettings["folders"];
    update({ ...draft, folders });
  };

  async function choose(category: Category) {
    const folder = await pickFolder(`Folder for ${CATEGORY_LABEL[category].toLowerCase()} files`);
    if (folder) setFolder(category, folder);
  }

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft) return;
    setState("saving");
    setSaveError(null);
    try {
      setDraft(await updateLibrarySettings(draft));
      setState("saved");
    } catch (e) {
      setSaveError(toIpcError(e).message);
      setState("idle");
    }
  }

  return (
    <form
      aria-label="Library organisation"
      onSubmit={(e) => void submit(e)}
      className="space-y-3 text-sm"
    >
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          className="accent-[var(--color-primary)]"
          checked={draft.organizeByCategory}
          onChange={(e) => {
            update({ ...draft, organizeByCategory: e.target.checked });
          }}
        />
        Move new downloads into a folder for their category
      </label>
      <p className="text-xs text-muted-foreground">
        Applies to downloads that finish from now on. Categories without a folder stay where they
        were saved; playlists keep their own subfolder.
      </p>
      <ul className="divide-y divide-border/60 rounded-md border" aria-label="Category folders">
        {CATEGORIES.map((category) => {
          const folder = draft.folders[category];
          const label = CATEGORY_LABEL[category];
          return (
            <li key={category} className="flex items-center gap-3 px-3 py-2">
              <span className="w-24 shrink-0">{label}</span>
              <span
                className="selectable min-w-0 flex-1 truncate text-xs text-muted-foreground"
                title={folder}
              >
                {folder ?? "Not set"}
              </span>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={!draft.organizeByCategory}
                aria-label={`Choose ${label.toLowerCase()} folder`}
                onClick={() => void choose(category)}
              >
                <FolderOpen /> Choose…
              </Button>
              {folder ? (
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  className="size-8"
                  aria-label={`Clear ${label.toLowerCase()} folder`}
                  onClick={() => {
                    setFolder(category, null);
                  }}
                >
                  <X />
                </Button>
              ) : null}
            </li>
          );
        })}
      </ul>
      <div className="flex items-center gap-3">
        <Button type="submit" size="sm" disabled={state === "saving"}>
          {state === "saving" ? <Loader2 className="animate-spin" /> : null}
          Save library settings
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
