import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type * as Commands from "@/lib/ipc/commands";
import { getAppInfo } from "@/lib/ipc/commands";

import { AboutPanel } from "./AboutPanel";

vi.mock("@/lib/ipc/commands", async (importOriginal) => ({
  ...(await importOriginal<typeof Commands>()),
  getAppInfo: vi.fn(),
}));

const INFO = {
  name: "RDownloader",
  version: "0.1.0",
  databasePath: "/data/rdownloader.db",
  schemaVersion: 1,
};

describe("AboutPanel", () => {
  it("shows a loading state, then the backend's facts", async () => {
    vi.mocked(getAppInfo).mockResolvedValueOnce(INFO);
    render(<AboutPanel />);

    expect(screen.getByRole("status")).toHaveTextContent("Loading");
    expect(await screen.findByText("RDownloader 0.1.0")).toBeInTheDocument();
    expect(screen.getByText("v1")).toBeInTheDocument();
    expect(screen.getByText("/data/rdownloader.db")).toBeInTheDocument();
  });

  it("shows the error and recovers on retry", async () => {
    const user = userEvent.setup();
    vi.mocked(getAppInfo)
      .mockRejectedValueOnce({ code: "DATABASE", message: "database is locked" })
      .mockResolvedValueOnce(INFO);
    render(<AboutPanel />);

    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");

    await user.click(screen.getByRole("button", { name: "Try again" }));

    expect(await screen.findByText("RDownloader 0.1.0")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
