import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

import { DEFAULT_VIEW } from "@/app/navigation";
import { useNavigationStore } from "@/stores/navigation-store";

afterEach(() => {
  cleanup();
  useNavigationStore.setState({ view: DEFAULT_VIEW });
});
