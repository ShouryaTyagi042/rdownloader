import { create } from "zustand";

import { DEFAULT_VIEW, type ViewId } from "@/app/navigation";

interface NavigationState {
  view: ViewId;
  setView: (view: ViewId) => void;
}

export const useNavigationStore = create<NavigationState>()((set) => ({
  view: DEFAULT_VIEW,
  setView: (view) => {
    set({ view });
  },
}));
