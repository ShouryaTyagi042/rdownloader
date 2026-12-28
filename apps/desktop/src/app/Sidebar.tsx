import { useRef, type KeyboardEvent } from "react";

import { cn } from "@/lib/utils";
import { useNavigationStore } from "@/stores/navigation-store";

import { VIEWS, nextFocusIndex } from "./navigation";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);
const MOD = isMac ? "⌘" : "Ctrl+";

/**
 * Primary navigation. Arrow keys, Home and End move focus between items
 * (roving focus); Enter or Space opens the focused view.
 */
export function Sidebar() {
  const view = useNavigationStore((state) => state.view);
  const setView = useNavigationStore((state) => state.setView);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);

  function onKeyDown(event: KeyboardEvent<HTMLUListElement>) {
    const current = itemRefs.current.findIndex((el) => el === document.activeElement);
    if (current === -1) return;
    const next = nextFocusIndex(event.key, current, VIEWS.length);
    if (next === undefined) return;
    event.preventDefault();
    itemRefs.current[next]?.focus();
  }

  return (
    <nav
      aria-label="Main"
      className="flex w-56 shrink-0 flex-col gap-6 border-r bg-sidebar px-3 pt-5 pb-4"
    >
      <div className="flex items-center gap-2 px-2">
        <span
          aria-hidden
          className="grid size-7 place-items-center rounded-md bg-primary/15 text-sm font-semibold text-primary"
        >
          R
        </span>
        <span className="text-sm font-semibold tracking-tight">RDownloader</span>
      </div>

      <ul className="flex flex-col gap-0.5" onKeyDown={onKeyDown}>
        {VIEWS.map((item, index) => {
          const active = item.id === view;
          const Icon = item.icon;
          return (
            <li key={item.id}>
              <button
                ref={(el) => {
                  itemRefs.current[index] = el;
                }}
                type="button"
                tabIndex={active ? 0 : -1}
                aria-current={active ? "page" : undefined}
                aria-keyshortcuts={`${isMac ? "Meta" : "Control"}+${item.shortcut}`}
                onClick={() => {
                  setView(item.id);
                }}
                className={cn(
                  "group flex h-8 w-full items-center gap-2.5 rounded-md px-2 text-sm transition-colors",
                  active
                    ? "bg-accent text-accent-foreground"
                    : "text-muted-foreground hover:bg-accent/60 hover:text-accent-foreground",
                )}
              >
                <Icon aria-hidden className={cn("size-4", active && "text-primary")} />
                <span className="flex-1 text-left">{item.label}</span>
                <kbd
                  aria-hidden
                  className="font-mono text-[10px] text-muted-foreground/70 opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100"
                >
                  {MOD}
                  {item.shortcut}
                </kbd>
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
