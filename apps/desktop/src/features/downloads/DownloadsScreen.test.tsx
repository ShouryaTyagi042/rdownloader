import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { CommandError, addDownload, pauseDownload, retryDownload } from "@/lib/ipc/commands";
import { installBackend, makeTask } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");

const ID = "00000000-0000-4000-8000-000000000001";

function row(name: string) {
  const item = screen.getByText(name).closest("li");
  if (!item) throw new Error(`no row for ${name}`);
  return within(item);
}

describe("Downloads screen", () => {
  it("lists downloads with size, speed, ETA and percentage", async () => {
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
    render(<App />);

    await screen.findByText("archive.zip");
    const r = row("archive.zip");
    expect(r.getByText(/250 B of 1000 B/)).toBeInTheDocument();
    expect(r.getByText(/100 B\/s/)).toBeInTheDocument();
    expect(r.getByText(/8s left/)).toBeInTheDocument();
    expect(r.getByText("25%")).toBeInTheDocument();
    expect(r.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "25");
  });

  it("applies live progress events", async () => {
    const backend = installBackend({
      tasks: [makeTask({ status: "downloading", speedBps: 0, connections: 0 })],
    });
    render(<App />);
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
    expect(screen.getByText("1 downloading · 2.0 KB/s")).toBeInTheDocument();
  });

  it("shows downloads that arrive as events", async () => {
    const backend = installBackend();
    render(<App />);
    await screen.findByText("No downloads yet");

    act(() => {
      backend.emitTask(makeTask({ filename: "from-event.iso" }));
    });

    expect(screen.getByText("from-event.iso")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "In progress" })).toBeInTheDocument();
  });

  it("pauses through the backend and reflects the new state", async () => {
    const user = userEvent.setup();
    installBackend({
      tasks: [makeTask({ status: "downloading", speedBps: 10, connections: 1 })],
    });
    vi.mocked(pauseDownload).mockResolvedValue(
      makeTask({ status: "paused", byUser: true, note: null }),
    );
    render(<App />);

    await user.click(await screen.findByRole("button", { name: "Pause archive.zip" }));

    expect(pauseDownload).toHaveBeenCalledWith(ID);
    expect(await screen.findByRole("button", { name: "Resume archive.zip" })).toBeInTheDocument();
    expect(row("archive.zip").getByText(/^Paused/)).toBeInTheDocument();
  });

  it("shows why a download failed and offers retry", async () => {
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
    render(<App />);

    expect(await screen.findByText("The file was not found on the server.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Retry archive.zip" }));
    expect(retryDownload).toHaveBeenCalledWith(ID);
  });

  it("separates finished downloads and offers no actions on them", async () => {
    installBackend({
      tasks: [
        makeTask({
          status: "completed",
          completedAt: "2026-12-28T10:01:00Z",
          downloadedBytes: 1000,
        }),
      ],
    });
    render(<App />);

    const finished = await screen.findByRole("region", { name: "Finished" });
    expect(within(finished).getByText("archive.zip")).toBeInTheDocument();
    expect(within(finished).queryAllByRole("button")).toHaveLength(0);
  });

  it("adds a download from the form", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(addDownload).mockResolvedValue(makeTask({ filename: "new.bin" }));
    render(<App />);
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    await user.type(screen.getByLabelText("URL"), "https://example.com/new.bin");
    await user.type(screen.getByLabelText(/File name/), "new.bin");
    await user.click(screen.getByRole("button", { name: "Add" }));

    expect(addDownload).toHaveBeenCalledWith({
      url: "https://example.com/new.bin",
      filename: "new.bin",
      startPaused: false,
    });
    expect(await screen.findByText("new.bin")).toBeInTheDocument();
    expect(screen.queryByRole("form", { name: "Add download" })).not.toBeInTheDocument();
  });

  it("keeps the form open and shows backend validation errors", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(addDownload).mockRejectedValue(
      new CommandError({ code: "VALIDATION", message: "only http and https URLs are supported" }),
    );
    render(<App />);
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    await user.type(screen.getByLabelText("URL"), "https://example.com/x");
    await user.click(screen.getByRole("button", { name: "Add" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("only http and https");
    expect(screen.getByRole("form", { name: "Add download" })).toBeInTheDocument();
  });

  it("closes the form with Escape", async () => {
    const user = userEvent.setup();
    installBackend();
    render(<App />);
    await screen.findByText("No downloads yet");

    await user.click(screen.getByRole("button", { name: "Add download" }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("form", { name: "Add download" })).not.toBeInTheDocument();
  });

  it("warns when the engine is unavailable", async () => {
    installBackend({
      health: { state: "unavailable", reason: "aria2c was not found" },
    });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("aria2c was not found");
  });

  it("shows a load error instead of an empty list", async () => {
    installBackend();
    const { listDownloads } = await import("@/lib/ipc/commands");
    vi.mocked(listDownloads).mockRejectedValue(
      new CommandError({ code: "DATABASE", message: "database is locked" }),
    );
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  });
});
