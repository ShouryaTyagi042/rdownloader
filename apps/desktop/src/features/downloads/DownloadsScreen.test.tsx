import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import {
  CommandError,
  addDownload,
  listDownloads,
  moveDownload,
  openDownload,
  openSourcePage,
  pauseAll,
  pauseDownload,
  removeDownload,
  resumeAll,
  retryDownload,
  revealDownload,
  setSlowMode,
} from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { installBackend, makeTask } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

const ID = "00000000-0000-4000-8000-000000000001";

function row(name: string) {
  const item = screen.getByText(name).closest("li");
  if (!item) throw new Error(`no row for ${name}`);
  return within(item);
}

async function renderLoaded() {
  render(<App />);
  await waitFor(() => {
    expect(screen.queryByText("Loading downloads…")).not.toBeInTheDocument();
  });
}

describe("Downloads screen: list and live updates", () => {
  it("shows size, speed, ETA, percentage and connections", async () => {
    installBackend({
      tasks: [
        makeTask({
          status: "downloading",
          speedBps: 100,
          connections: 4,
          downloadedBytes: 250,
          totalBytes: 1000,
        }),
      ],
    });
    await renderLoaded();

    await screen.findByText("archive.zip");
    const r = row("archive.zip");
    expect(r.getByText(/250 B of 1000 B · 100 B\/s · 8s left · 4 connections/)).toBeInTheDocument();
    expect(r.getByText("25%")).toBeInTheDocument();
    expect(r.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25");
  });

  it("applies live progress and shows slots and speed in the header", async () => {
    const backend = installBackend({
      tasks: [makeTask({ status: "downloading", speedBps: 0, connections: 0 })],
    });
    await renderLoaded();
    await screen.findByText("archive.zip");

    act(() => {
      backend.emitProgress({
        updates: [
          { id: ID, downloadedBytes: 500, totalBytes: 1000, speedBps: 2048, connections: 4 },
        ],
        stats: { downloadSpeedBps: 2048, active: 1, waiting: 0, stopped: 0 },
      });
    });

    expect(row("archive.zip").getByText("50%")).toBeInTheDocument();
    expect(screen.getByText("1 of 3 slots in use · 2.0 KB/s")).toBeInTheDocument();
  });

  it("adds and removes rows from backend events", async () => {
    const backend = installBackend();
    await renderLoaded();
    await screen.findByText("No downloads yet");

    act(() => {
      backend.emitTask(makeTask({ filename: "from-event.iso" }));
    });
    expect(screen.getByRole("region", { name: "Queued" })).toBeInTheDocument();

    act(() => {
      backend.emitRemoved(ID);
    });
    expect(screen.queryByText("from-event.iso")).not.toBeInTheDocument();
  });

  it("shows a load error instead of an empty list", async () => {
    installBackend();
    vi.mocked(listDownloads).mockRejectedValue(
      new CommandError({ code: "DATABASE", message: "database is locked" }),
    );
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  });

  it("warns when the engine is unavailable", async () => {
    installBackend({ health: { state: "unavailable", reason: "aria2c was not found" } });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("aria2c was not found");
  });
});

describe("Downloads screen: filters and search", () => {
  const tasks = [
    makeTask({
      id: "a",
      filename: "movie.mkv",
      status: "downloading",
      speedBps: 1,
      connections: 1,
    }),
    makeTask({
      id: "b",
      filename: "notes.pdf",
      status: "completed",
      completedAt: "2026-12-28T10:00:00Z",
    }),
    makeTask({
      id: "c",
      filename: "broken.zip",
      status: "failed",
      error: { code: "aria2:3", message: "The file was not found on the server." },
    }),
  ];

  it("filters by tab and shows counts", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("movie.mkv");

    expect(screen.getByRole("tab", { name: "All 3" })).toHaveAttribute("aria-selected", "true");
    await user.click(screen.getByRole("tab", { name: "Completed 1" }));

    expect(screen.getByText("notes.pdf")).toBeInTheDocument();
    expect(screen.queryByText("movie.mkv")).not.toBeInTheDocument();
  });

  it("searches by name and explains an empty result", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("movie.mkv");

    await user.type(screen.getByRole("searchbox", { name: "Search downloads" }), "notes");
    expect(screen.getByText("notes.pdf")).toBeInTheDocument();
    expect(screen.queryByText("broken.zip")).not.toBeInTheDocument();

    await user.clear(screen.getByRole("searchbox"));
    await user.type(screen.getByRole("searchbox"), "zzz");
    expect(screen.getByText("Nothing matches")).toBeInTheDocument();
  });

  it("focuses search with ⌘F and clears it with Escape", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("movie.mkv");

    await user.keyboard("{Meta>}f{/Meta}");
    const search = screen.getByRole("searchbox");
    expect(search).toHaveFocus();
    await user.keyboard("pdf{Escape}");
    expect(search).toHaveValue("");
  });
});

describe("Downloads screen: actions", () => {
  it("pauses through the backend and reflects the new state", async () => {
    const user = userEvent.setup();
    installBackend({ tasks: [makeTask({ status: "downloading", speedBps: 10, connections: 1 })] });
    vi.mocked(pauseDownload).mockResolvedValue(
      makeTask({ status: "paused", byUser: true, note: null }),
    );
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "Pause archive.zip" }));

    expect(pauseDownload).toHaveBeenCalledWith(ID);
    expect(await screen.findByRole("button", { name: "Resume archive.zip" })).toBeInTheDocument();
  });

  it("retries a failed download and shows why it failed", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [
        makeTask({
          status: "failed",
          error: { code: "aria2:3", message: "The file was not found on the server." },
        }),
      ],
    });
    vi.mocked(retryDownload).mockResolvedValue(makeTask({ status: "queued" }));
    await renderLoaded();

    expect(await screen.findByText("The file was not found on the server.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Retry archive.zip" }));
    expect(retryDownload).toHaveBeenCalledWith(ID);
  });

  it("opens and reveals completed downloads by id", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [
        makeTask({
          status: "completed",
          completedAt: "2026-12-28T10:01:00Z",
          downloadedBytes: 1000,
        }),
      ],
    });
    vi.mocked(openDownload).mockResolvedValue(undefined);
    vi.mocked(revealDownload).mockResolvedValue(undefined);
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "Open archive.zip" }));
    await user.click(screen.getByRole("button", { name: "Show in Finder archive.zip" }));

    expect(openDownload).toHaveBeenCalledWith(ID);
    expect(revealDownload).toHaveBeenCalledWith(ID);
  });

  it("shows a row-level error when opening fails", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [makeTask({ status: "completed", completedAt: "2026-12-28T10:01:00Z" })],
    });
    vi.mocked(openDownload).mockRejectedValue(
      new CommandError({ code: "NOT_FOUND", message: "the file is no longer at /dl/archive.zip" }),
    );
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "Open archive.zip" }));
    expect(await row("archive.zip").findByRole("alert")).toHaveTextContent("no longer at");
  });

  it("removes a finished download from the More menu", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [makeTask({ status: "cancelled" })],
    });
    vi.mocked(removeDownload).mockResolvedValue(undefined);
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "More actions for archive.zip" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove from list" }));

    expect(removeDownload).toHaveBeenCalledWith(ID);
    expect(await screen.findByText("No downloads yet")).toBeInTheDocument();
  });

  it("moves a queued download to the top of the queue", async () => {
    const user = userEvent.setup();
    installBackend({ tasks: [makeTask({ status: "queued" })] });
    vi.mocked(moveDownload).mockResolvedValue(makeTask({ status: "queued", priority: 1 }));
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "More actions for archive.zip" }));
    await user.click(await screen.findByRole("menuitem", { name: "Move to top of queue" }));

    expect(moveDownload).toHaveBeenCalledWith(ID, "front");
  });

  it("pauses and resumes everything from the header", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [
        makeTask({ id: "a", status: "downloading", speedBps: 1, connections: 1 }),
        makeTask({ id: "b", filename: "b.bin", status: "paused", byUser: true, note: null }),
      ],
    });
    vi.mocked(pauseAll).mockResolvedValue(1);
    vi.mocked(resumeAll).mockResolvedValue(1);
    await renderLoaded();

    await user.click(await screen.findByRole("button", { name: "Pause all" }));
    await user.click(screen.getByRole("button", { name: "Resume all" }));

    expect(pauseAll).toHaveBeenCalledOnce();
    expect(resumeAll).toHaveBeenCalledOnce();
  });
});

describe("Add download dialog", () => {
  it("opens with ⌘N and sends a full request", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(addDownload).mockResolvedValue(makeTask({ filename: "new.bin" }));
    vi.mocked(pickFolder).mockResolvedValue("/Users/me/Movies");
    await renderLoaded();
    await screen.findByText("No downloads yet");

    await user.keyboard("{Meta>}n{/Meta}");
    const dialog = await screen.findByRole("dialog", { name: "Add download" });
    const d = within(dialog);
    await user.type(d.getByLabelText("URL"), "https://example.com/new.bin");
    await user.type(d.getByLabelText(/File name/), "new.bin");
    await user.click(d.getByRole("button", { name: "Choose folder" }));
    await user.click(d.getByRole("radio", { name: /Start now/ }));
    await user.click(d.getByText("HTTP headers and advanced options"));
    await user.click(d.getByRole("button", { name: "Add header" }));
    await user.type(d.getByLabelText("Header 1 name"), "Referer");
    await user.type(d.getByLabelText("Header 1 value"), "https://example.com/");
    await user.type(d.getByLabelText(/Speed limit/), "256");
    await user.click(d.getByRole("button", { name: "Add download" }));

    expect(addDownload).toHaveBeenCalledWith({
      url: "https://example.com/new.bin",
      filename: "new.bin",
      destinationDir: "/Users/me/Movies",
      headers: [{ name: "Referer", value: "https://example.com/" }],
      speedLimitBps: 256 * 1024,
      queuePosition: "front",
    });
    expect(await screen.findByText("new.bin")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("warns that sign-in headers are not saved", async () => {
    const user = userEvent.setup();
    installBackend();
    await renderLoaded();
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    const d = within(await screen.findByRole("dialog"));
    await user.click(d.getByText("HTTP headers and advanced options"));
    await user.click(d.getByRole("button", { name: "Add header" }));
    await user.type(d.getByLabelText("Header 1 name"), "Cookie");

    expect(d.getByRole("note")).toHaveTextContent("never saved");
  });

  it("keeps the dialog open and shows backend validation errors", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(addDownload).mockRejectedValue(
      new CommandError({ code: "VALIDATION", message: "only http and https URLs are supported" }),
    );
    await renderLoaded();
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    const d = within(await screen.findByRole("dialog"));
    await user.type(d.getByLabelText("URL"), "https://example.com/x");
    await user.click(d.getByRole("button", { name: "Add download" }));

    expect(await d.findByRole("alert")).toHaveTextContent("only http and https");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("closes with Escape", async () => {
    const user = userEvent.setup();
    installBackend();
    await renderLoaded();
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("Downloads screen: slow mode and source pages", () => {
  it("turns slow mode on, changes its limit and turns it off", async () => {
    const user = userEvent.setup();
    installBackend();
    await renderLoaded();
    const toggle = await screen.findByRole("button", { name: "Slow mode" });
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByLabelText("Slow mode speed limit")).not.toBeInTheDocument();

    await user.click(toggle);
    expect(setSlowMode).toHaveBeenLastCalledWith({ enabled: true, limitBps: 2 * 1024 * 1024 });
    expect(toggle).toHaveAttribute("aria-pressed", "true");

    await user.selectOptions(screen.getByLabelText("Slow mode speed limit"), "512 KB/s");
    expect(setSlowMode).toHaveBeenLastCalledWith({ enabled: true, limitBps: 512 * 1024 });
    await user.click(toggle);
    expect(setSlowMode).toHaveBeenLastCalledWith({ enabled: false, limitBps: 512 * 1024 });
  });

  it("opens the source page of a failed download", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [
        makeTask({
          status: "failed",
          error: { code: "aria2:22", message: "status=403" },
          pageUrl: "https://example.com/videos/1",
        }),
      ],
    });
    await renderLoaded();
    await user.click(await screen.findByRole("button", { name: "open the source page" }));
    expect(openSourcePage).toHaveBeenCalledWith(ID);
  });

  it("offers no source page when none was recorded", async () => {
    installBackend({
      tasks: [makeTask({ status: "failed", error: { code: "x", message: "boom" } })],
    });
    await renderLoaded();
    await screen.findByText("boom");
    expect(screen.queryByRole("button", { name: "open the source page" })).not.toBeInTheDocument();
  });
});

describe("Downloads screen: multiple selection and folders", () => {
  const tasks = [
    makeTask({
      id: "a",
      filename: "lesson-1.mp4",
      status: "failed",
      error: { code: "x", message: "expired" },
      pageUrl: "https://example.com/watch/1",
      destinationDir: "/Users/me/Downloads/Sample course",
    }),
    makeTask({
      id: "b",
      filename: "lesson-2.mp4",
      status: "paused",
      byUser: true,
      note: null,
      pageUrl: "https://example.com/watch/2",
      destinationDir: "/Users/me/Downloads/Sample course",
    }),
    makeTask({ id: "c", filename: "other.zip", status: "queued" }),
  ];

  it("opens and copies the source pages of every selected download", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("lesson-1.mp4");

    await user.click(screen.getByRole("checkbox", { name: "Select lesson-1.mp4" }));
    await user.click(screen.getByRole("checkbox", { name: "Select lesson-2.mp4" }));
    const bar = within(screen.getByRole("toolbar", { name: "Selected downloads" }));
    expect(bar.getByText("2 selected")).toBeInTheDocument();

    await user.click(bar.getByRole("button", { name: "Open source pages" }));
    // In list order: the paused one sits in Queued, above Failed.
    expect(openSourcePage).toHaveBeenNthCalledWith(1, "b");
    expect(openSourcePage).toHaveBeenNthCalledWith(2, "a");

    await user.click(bar.getByRole("button", { name: "Copy" }));
    await user.click(await screen.findByRole("menuitem", { name: /Copy source page links/ }));
    expect(await navigator.clipboard.readText()).toBe(
      "https://example.com/watch/2\nhttps://example.com/watch/1",
    );
    expect(bar.getByRole("status")).toHaveTextContent("Copied 2 source page links.");
  });

  it("runs an action only on the selected downloads it applies to", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    vi.mocked(retryDownload).mockResolvedValue(tasks[0] ?? makeTask());
    await renderLoaded();
    await screen.findByText("lesson-1.mp4");

    await user.click(screen.getByRole("checkbox", { name: "Select all shown downloads" }));
    const bar = within(screen.getByRole("toolbar"));
    expect(bar.getByText("3 selected")).toBeInTheDocument();
    await user.click(bar.getByRole("button", { name: /Retry/ }));

    expect(retryDownload).toHaveBeenCalledOnce();
    expect(retryDownload).toHaveBeenCalledWith("a");

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("toolbar")).not.toBeInTheDocument();
  });

  it("selects a range with Shift-click and everything shown with ⌘A", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("lesson-1.mp4");

    await user.click(screen.getByRole("checkbox", { name: "Select lesson-2.mp4" }));
    await user.keyboard("{Shift>}");
    await user.click(screen.getByRole("checkbox", { name: "Select other.zip" }));
    await user.keyboard("{/Shift}");
    expect(within(screen.getByRole("toolbar")).getByText("2 selected")).toBeInTheDocument();

    await user.keyboard("{Meta>}a{/Meta}");
    expect(within(screen.getByRole("toolbar")).getByText("3 selected")).toBeInTheDocument();
  });

  it("narrows to a subfolder and selects everything in it", async () => {
    const user = userEvent.setup();
    installBackend({ tasks });
    await renderLoaded();
    await screen.findByText("lesson-1.mp4");

    await user.click(screen.getByRole("button", { name: "Folder: all folders" }));
    await user.click(
      await screen.findByRole("menuitem", { name: "Select all in Downloads/Sample course" }),
    );

    expect(screen.queryByText("other.zip")).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Folder: Downloads/Sample course" }),
    ).toBeInTheDocument();
    expect(within(screen.getByRole("toolbar")).getByText("2 selected")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Select lesson-1.mp4" })).toBeChecked();
  });
});
