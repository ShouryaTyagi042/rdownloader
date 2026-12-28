import type {
  AutomationSettings,
  AutomationStatus,
  BandwidthSchedule,
  DownloadRule,
} from "@rdownloader/shared";
import { create } from "zustand";

import {
  deleteRule,
  deleteSchedule,
  getAutomationSettings,
  getAutomationStatus,
  listRules,
  listSchedules,
  reorderRules,
  saveRule,
  saveSchedule,
  toIpcError,
  updateAutomationSettings,
} from "@/lib/ipc/commands";
import { onAutomationStatus } from "@/lib/ipc/events";

interface AutomationState {
  status: AutomationStatus | null;
  /** The crash-recovery notice was dismissed this session. */
  recoveryDismissed: boolean;
  settings: AutomationSettings | null;
  rules: DownloadRule[];
  schedules: BandwidthSchedule[];
  loadError: string | null;
  init: () => Promise<void>;
  dismissRecovery: () => void;
  loadConfig: () => Promise<void>;
  saveSettings: (settings: AutomationSettings) => Promise<void>;
  saveRule: (rule: DownloadRule) => Promise<DownloadRule>;
  deleteRule: (id: string) => Promise<void>;
  moveRule: (id: string, by: -1 | 1) => Promise<void>;
  saveSchedule: (schedule: BandwidthSchedule) => Promise<BandwidthSchedule>;
  deleteSchedule: (id: string) => Promise<void>;
}

let subscribed = false;

export const useAutomationStore = create<AutomationState>()((set, get) => ({
  status: null,
  recoveryDismissed: false,
  settings: null,
  rules: [],
  schedules: [],
  loadError: null,

  init: async () => {
    if (!subscribed) {
      subscribed = true;
      await onAutomationStatus((status) => {
        set({ status });
      });
    }
    try {
      set({ status: await getAutomationStatus() });
    } catch {
      // The banner is informational; Downloads works without it.
    }
  },

  dismissRecovery: () => {
    set({ recoveryDismissed: true });
  },

  loadConfig: async () => {
    try {
      const [settings, rules, schedules] = await Promise.all([
        getAutomationSettings(),
        listRules(),
        listSchedules(),
      ]);
      set({ settings, rules, schedules, loadError: null });
    } catch (error) {
      set({ loadError: toIpcError(error).message });
    }
  },

  saveSettings: async (settings) => {
    set({ settings: await updateAutomationSettings(settings) });
  },

  saveRule: async (rule) => {
    const saved = await saveRule(rule);
    set({ rules: await listRules() });
    return saved;
  },

  deleteRule: async (id) => {
    await deleteRule(id);
    set((s) => ({ rules: s.rules.filter((r) => r.id !== id) }));
  },

  moveRule: async (id, by) => {
    const ids = get().rules.map((r) => r.id);
    const from = ids.indexOf(id);
    const to = from + by;
    if (from < 0 || to < 0 || to >= ids.length) return;
    [ids[from], ids[to]] = [ids[to] ?? id, ids[from] ?? id];
    set({ rules: await reorderRules(ids) });
  },

  saveSchedule: async (schedule) => {
    const saved = await saveSchedule(schedule);
    set({ schedules: await listSchedules() });
    return saved;
  },

  deleteSchedule: async (id) => {
    await deleteSchedule(id);
    set((s) => ({ schedules: s.schedules.filter((x) => x.id !== id) }));
  },
}));

export function resetAutomationStore(): void {
  subscribed = false;
  useAutomationStore.setState({
    status: null,
    recoveryDismissed: false,
    settings: null,
    rules: [],
    schedules: [],
    loadError: null,
  });
}
