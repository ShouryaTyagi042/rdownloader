import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { CommandError, updateEngineSettings } from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { useNavigationStore } from "@/stores/navigation-store";
import { installBackend } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

async function openSettings() {
  useNavigationStore.setState({ view: "settings" });
  render(<App />);
  return screen.findByRole("form", { name: "Download engine settings" });
}

describe("Settings screen", () => {
  it("shows the engine status", async () => {
    installBackend({ health: { state: "running", version: "1.37.0" } });
    await openSettings();
    expect(await screen.findByText("Running · aria2 1.37.0")).toBeInTheDocument();
  });

  it("saves the download folder, startup behaviour and limits", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(pickFolder).mockResolvedValue("/Users/me/Downloads/RD");
    vi.mocked(updateEngineSettings).mockImplementation((s) => Promise.resolve(s));
    await openSettings();

    await user.click(screen.getByRole("button", { name: /Choose/ }));
    await waitFor(() => {
      expect(screen.getByLabelText(/Download folder/)).toHaveValue("/Users/me/Downloads/RD");
    });
    await user.click(screen.getByRole("checkbox", { name: /Resume unfinished downloads/ }));
    const concurrent = screen.getByLabelText(/Simultaneous downloads/);
    await user.clear(concurrent);
    await user.type(concurrent, "5");
    await user.click(screen.getByRole("button", { name: "Save engine settings" }));

    expect(updateEngineSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        defaultDownloadDir: "/Users/me/Downloads/RD",
        resumeOnStartup: false,
        maxConcurrentDownloads: 5,
      }),
    );
    expect(await screen.findByRole("button", { name: "Saved" })).toBeInTheDocument();
  });

  it("resets the folder to the system Downloads folder", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(pickFolder).mockResolvedValue("/tmp/x");
    await openSettings();

    await user.click(screen.getByRole("button", { name: /Choose/ }));
    await user.click(await screen.findByRole("button", { name: "Use the Downloads folder" }));
    expect(screen.getByLabelText(/Download folder/)).toHaveValue("");
  });

  it("shows backend validation errors", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(updateEngineSettings).mockRejectedValue(
      new CommandError({
        code: "VALIDATION",
        message: "destination must be an existing absolute folder: nope",
      }),
    );
    await openSettings();

    await user.click(screen.getByRole("button", { name: "Save engine settings" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("existing absolute folder");
  });
});
