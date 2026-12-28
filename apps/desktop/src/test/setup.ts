import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

import { DEFAULT_VIEW } from "@/app/navigation";
import { useNavigationStore } from "@/stores/navigation-store";

// Don't import modules that depend on IPC here: setup runs before each test
// file registers its mocks, so they would bind to the real Tauri API.
afterEach(() => {
  cleanup();
  useNavigationStore.setState({ view: DEFAULT_VIEW });
  vi.resetAllMocks();
});
