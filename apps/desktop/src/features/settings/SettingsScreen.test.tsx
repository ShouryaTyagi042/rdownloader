import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { CommandError, updateEngineSettings, updateLibrarySettings } from "@/lib/ipc/commands";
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
    const engine = await openSettings();

    await user.click(within(engine).getByRole("button", { name: /Choose/ }));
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
    const engine = await openSettings();

    await user.click(within(engine).getByRole("button", { name: /Choose/ }));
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

describe("Library settings", () => {
  it("chooses category folders and saves them", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(pickFolder).mockResolvedValue("/Users/me/Movies");
    vi.mocked(updateLibrarySettings).mockImplementation((s) => Promise.resolve(s));
    await openSettings();
    const form = await screen.findByRole("form", { name: "Library organisation" });

    const choose = within(form).getByRole("button", { name: "Choose video folder" });
    expect(choose).toBeDisabled();
    await user.click(
      within(form).getByLabelText("Move new downloads into a folder for their category"),
    );
    await user.click(choose);
    expect(within(form).getByText("/Users/me/Movies")).toBeInTheDocument();
    await user.click(within(form).getByRole("button", { name: "Save library settings" }));
    expect(updateLibrarySettings).toHaveBeenCalledWith({
      organizeByCategory: true,
      folders: { video: "/Users/me/Movies" },
    });
    expect(await within(form).findByText("Saved")).toBeInTheDocument();

    await user.click(within(form).getByRole("button", { name: "Clear video folder" }));
    expect(within(form).queryByText("/Users/me/Movies")).toBeNull();
  });
});
