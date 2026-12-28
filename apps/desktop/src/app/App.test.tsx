import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type * as Commands from "@/lib/ipc/commands";
import { getAppInfo } from "@/lib/ipc/commands";

import { App } from "./App";

// The shell is tested without a Tauri backend: only the IPC boundary is
// replaced, so everything above it runs for real.
vi.mock("@/lib/ipc/commands", async (importOriginal) => ({
  ...(await importOriginal<typeof Commands>()),
  getAppInfo: vi.fn(),
}));

beforeEach(() => {
  vi.mocked(getAppInfo).mockResolvedValue({
    name: "RDownloader",
    version: "0.1.0",
    databasePath: "/data/rdownloader.db",
    schemaVersion: 1,
  });
});

function navItem(name: string) {
  return screen.getByRole("button", { name: new RegExp(`^${name}`) });
}

describe("App shell", () => {
  it("opens on Downloads with the honest empty state", () => {
    render(<App />);
    expect(screen.getByRole("heading", { level: 1, name: "Downloads" })).toBeInTheDocument();
    expect(screen.getByText("No downloads yet")).toBeInTheDocument();
    expect(navItem("Downloads")).toHaveAttribute("aria-current", "page");
  });

  it("lists all five sections", () => {
    render(<App />);
    for (const label of ["Downloads", "Media Capture", "Library", "History", "Settings"]) {
      expect(navItem(label)).toBeInTheDocument();
    }
  });

  it("switches screens on click", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(navItem("Library"));

    expect(screen.getByRole("heading", { level: 1, name: "Library" })).toBeInTheDocument();
    expect(navItem("Library")).toHaveAttribute("aria-current", "page");
    expect(navItem("Downloads")).not.toHaveAttribute("aria-current");
  });

  it("moves focus with arrow keys and opens with Enter", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.tab();
    expect(navItem("Downloads")).toHaveFocus();

    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(navItem("Library")).toHaveFocus();

    await user.keyboard("{ArrowUp}{ArrowUp}{ArrowUp}");
    expect(navItem("Settings")).toHaveFocus();

    await user.keyboard("{Enter}");
    expect(screen.getByRole("heading", { level: 1, name: "Settings" })).toBeInTheDocument();
  });

  it("keeps a single tab stop in the sidebar", () => {
    render(<App />);
    const tabbable = screen
      .getAllByRole("button")
      .filter((el) => el.closest("nav") && el.getAttribute("tabindex") === "0");
    expect(tabbable).toHaveLength(1);
  });

  it("jumps to a view with ⌘ + digit", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.keyboard("{Meta>}4{/Meta}");
    expect(screen.getByRole("heading", { level: 1, name: "History" })).toBeInTheDocument();

    await user.keyboard("{Control>}5{/Control}");
    expect(screen.getByRole("heading", { level: 1, name: "Settings" })).toBeInTheDocument();
  });
});
