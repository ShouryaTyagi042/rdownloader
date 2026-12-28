import type { DownloadRule, RulePriority } from "@rdownloader/shared";
import { ArrowDown, ArrowUp, FolderOpen, Loader2, Pencil, Plus, Trash2 } from "lucide-react";
import { useId, useState, type SubmitEvent } from "react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { CATEGORIES, CATEGORY_LABEL } from "@/features/library/library-model";
import { toIpcError } from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { cn } from "@/lib/utils";
import { useAutomationStore } from "@/stores/automation-store";

import {
  RULE_PRESETS,
  describeRule,
  emptyRule,
  splitList,
  toggleCategory,
} from "./automation-model";

const inputClass =
  "h-8 w-full rounded-md border bg-background px-2 text-sm outline-none focus-visible:border-primary";

/** Download rules: each can be switched on and off, reordered and edited. */
export function RulesPanel() {
  const rules = useAutomationStore((s) => s.rules);
  const { saveRule, deleteRule, moveRule } = useAutomationStore.getState();
  const [editing, setEditing] = useState<DownloadRule | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function act(run: () => Promise<unknown>) {
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(toIpcError(e).message);
    }
  }

  return (
    <section aria-labelledby="rules-heading" className="space-y-3">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h3 id="rules-heading" className="text-sm font-medium">
            Download rules
          </h3>
          <p className="text-xs text-muted-foreground">
            Checked top to bottom; for each action the first matching rule wins. A folder you pick
            when adding a download always wins.
          </p>
        </div>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => {
            setEditing(emptyRule());
          }}
        >
          <Plus /> New rule
        </Button>
      </div>

      {rules.length === 0 ? (
        <div className="space-y-2 rounded-md border border-dashed px-3 py-3 text-sm">
          <p className="text-muted-foreground">No rules yet. Start from an example:</p>
          <div className="flex flex-wrap gap-2">
            {RULE_PRESETS.map((p) => (
              <Button
                key={p.key}
                size="sm"
                variant="ghost"
                className="border"
                onClick={() => {
                  setEditing(structuredClone(p.rule));
                }}
              >
                {p.label}
              </Button>
            ))}
          </div>
        </div>
      ) : (
        <ol aria-label="Download rules" className="divide-y divide-border/60 rounded-md border">
          {rules.map((rule, i) => (
            <li key={rule.id} className="flex items-center gap-3 px-3 py-2 text-sm">
              <input
                type="checkbox"
                role="switch"
                aria-label={`Enable ${rule.name}`}
                className="accent-[var(--color-primary)]"
                checked={rule.enabled}
                onChange={(e) => void act(() => saveRule({ ...rule, enabled: e.target.checked }))}
              />
              <div className={cn("min-w-0 flex-1", !rule.enabled && "opacity-50")}>
                <p className="truncate font-medium">{rule.name}</p>
                <p className="truncate text-xs text-muted-foreground" title={describeRule(rule)}>
                  {describeRule(rule)}
                </p>
              </div>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Move ${rule.name} up`}
                disabled={i === 0}
                onClick={() => void act(() => moveRule(rule.id, -1))}
              >
                <ArrowUp />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Move ${rule.name} down`}
                disabled={i === rules.length - 1}
                onClick={() => void act(() => moveRule(rule.id, 1))}
              >
                <ArrowDown />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Edit ${rule.name}`}
                onClick={() => {
                  setEditing(rule);
                }}
              >
                <Pencil />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="size-7"
                aria-label={`Delete ${rule.name}`}
                onClick={() => void act(() => deleteRule(rule.id))}
              >
                <Trash2 />
              </Button>
            </li>
          ))}
        </ol>
      )}
      {error ? (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      ) : null}

      <Dialog
        open={editing !== null}
        onOpenChange={(open) => {
          if (!open) setEditing(null);
        }}
      >
        <DialogContent aria-describedby={undefined}>
          {editing ? (
            <RuleEditor
              initial={editing}
              onDone={() => {
                setEditing(null);
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>
    </section>
  );
}

function RuleEditor({ initial, onDone }: { initial: DownloadRule; onDone: () => void }) {
  const [rule, setRule] = useState<DownloadRule>(initial);
  const [sites, setSites] = useState(initial.conditions.domains.join(", "));
  const [types, setTypes] = useState(initial.conditions.extensions.join(", "));
  const [kib, setKib] = useState(
    initial.actions.speedLimitBps !== undefined
      ? String(Math.round(initial.actions.speedLimitBps / 1024))
      : "",
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const id = useId();
  const saveRule = useAutomationStore((s) => s.saveRule);

  async function choose() {
    const folder = await pickFolder("Folder for this rule", rule.actions.folder ?? undefined);
    if (folder) setRule((r) => ({ ...r, actions: { ...r.actions, folder } }));
  }

  async function submit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const limit = Number.parseFloat(kib);
    const rest = without(rule.actions, "speedLimitBps");
    const next: DownloadRule = {
      ...rule,
      conditions: { ...rule.conditions, domains: splitList(sites), extensions: splitList(types) },
      actions:
        Number.isFinite(limit) && limit > 0
          ? { ...rest, speedLimitBps: Math.round(limit * 1024) }
          : rest,
    };
    setSaving(true);
    setError(null);
    try {
      await saveRule(next);
      onDone();
    } catch (e) {
      setError(toIpcError(e).message);
    } finally {
      setSaving(false);
    }
  }

  const setAction = (patch: Partial<DownloadRule["actions"]>) => {
    setRule((r) => ({ ...r, actions: { ...r.actions, ...patch } }));
  };

  return (
    <form aria-label="Edit rule" onSubmit={(e) => void submit(e)} className="space-y-4 text-sm">
      <div className="space-y-1">
        <DialogTitle>{initial.id ? "Edit rule" : "New rule"}</DialogTitle>
        <DialogDescription>Leave a condition empty to match anything.</DialogDescription>
      </div>
      <label className="block space-y-1">
        <span className="text-xs text-muted-foreground">Name</span>
        <input
          className={inputClass}
          required
          value={rule.name}
          onChange={(e) => {
            setRule({ ...rule, name: e.target.value });
          }}
        />
      </label>

      <fieldset className="space-y-2">
        <legend className="mb-1 text-xs font-medium text-muted-foreground">
          When the download…
        </legend>
        <label className="block space-y-1">
          <span className="text-xs">comes from these sites</span>
          <input
            className={inputClass}
            placeholder="example.com, files.example.org"
            value={sites}
            onChange={(e) => {
              setSites(e.target.value);
            }}
          />
        </label>
        <label className="block space-y-1">
          <span className="text-xs">has one of these file types</span>
          <input
            className={inputClass}
            placeholder="pdf, epub"
            value={types}
            onChange={(e) => {
              setTypes(e.target.value);
            }}
          />
        </label>
        <div className="space-y-1">
          <span id={`${id}-cats`} className="text-xs">
            is one of these kinds
          </span>
          <div
            role="group"
            aria-labelledby={`${id}-cats`}
            className="flex flex-wrap gap-x-4 gap-y-1"
          >
            {CATEGORIES.map((c) => (
              <label key={c} className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  className="accent-[var(--color-primary)]"
                  checked={rule.conditions.categories.includes(c)}
                  onChange={() => {
                    setRule({
                      ...rule,
                      conditions: {
                        ...rule.conditions,
                        categories: toggleCategory(rule.conditions.categories, c),
                      },
                    });
                  }}
                />
                {CATEGORY_LABEL[c]}
              </label>
            ))}
          </div>
        </div>
      </fieldset>

      <fieldset className="space-y-2">
        <legend className="mb-1 text-xs font-medium text-muted-foreground">Then…</legend>
        <div className="flex items-center gap-2">
          <span className="w-28 shrink-0 text-xs">Save to</span>
          <span className="selectable min-w-0 flex-1 truncate text-xs text-muted-foreground">
            {rule.actions.folder ?? "Default folder"}
          </span>
          <Button type="button" size="sm" variant="ghost" onClick={() => void choose()}>
            <FolderOpen /> Choose…
          </Button>
          {rule.actions.folder ? (
            <Button
              type="button"
              size="sm"
              variant="ghost"
              onClick={() => {
                setRule({ ...rule, actions: without(rule.actions, "folder") });
              }}
            >
              Clear
            </Button>
          ) : null}
        </div>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            className="accent-[var(--color-primary)]"
            checked={rule.actions.skipIfExists}
            onChange={(e) => {
              setAction({ skipIfExists: e.target.checked });
            }}
          />
          Skip it if a file with the same name already exists
        </label>
        <label className="flex items-center gap-2">
          <span className="w-28 shrink-0 text-xs">Speed limit</span>
          <input
            className={cn(inputClass, "w-28")}
            inputMode="decimal"
            placeholder="No limit"
            aria-label="Speed limit (KB/s)"
            value={kib}
            onChange={(e) => {
              setKib(e.target.value);
            }}
          />
          <span className="text-xs text-muted-foreground">KB/s</span>
        </label>
        <label className="flex items-center gap-2">
          <span className="w-28 shrink-0 text-xs">Priority</span>
          <select
            aria-label="Priority"
            className={cn(inputClass, "w-40")}
            value={rule.actions.priority ?? "normal"}
            onChange={(e) => {
              const v = e.target.value;
              if (v === "normal") {
                setRule({ ...rule, actions: without(rule.actions, "priority") });
              } else {
                setAction({ priority: v as RulePriority });
              }
            }}
          >
            <option value="normal">Normal</option>
            <option value="high">Start first</option>
            <option value="low">Start last</option>
          </select>
        </label>
      </fieldset>

      {error ? (
        <p role="alert" className="selectable text-xs text-destructive">
          {error}
        </p>
      ) : null}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={saving}>
          {saving ? <Loader2 className="animate-spin" /> : null}
          Save rule
        </Button>
      </div>
    </form>
  );
}

/** A copy of `actions` without an optional field. */
function without(
  actions: DownloadRule["actions"],
  key: "folder" | "speedLimitBps" | "priority",
): DownloadRule["actions"] {
  const copy = { ...actions };
  Reflect.deleteProperty(copy, key);
  return copy;
}
