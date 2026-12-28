import type { MediaExtractionResult, PlaylistItemView, PlaylistView } from "@rdownloader/shared";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import {
  downloadPlaylist,
  extractMedia,
  getPlaylist,
  importPlaylist,
  listPlaylists,
  updatePlaylistDefaults,
} from "@/lib/ipc/commands";
import { useNavigationStore } from "@/stores/navigation-store";
import { installBackend, makeTask } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

const URL = "https://video.example/playlist?list=open";
const ID = (n: number) => `00000000-0000-4000-8000-00000000001${String(n)}`;

function item(n: number, overrides: Partial<PlaylistItemView> = {}): PlaylistItemView {
  const titles = ["Sintel", "Tears of Steel", "Cosmos Laundromat"];
  return {
    entryId: `e${String(n)}`,
    position: n,
    url: `https://video.example/watch?v=${String(n)}`,
    title: titles[n - 1] ?? `Item ${String(n)}`,
    duration: 600 + n,
    thumbnail: `https://i.example/${String(n)}.jpg`,
    selected: true,
    downloadId: null,
    skipReason: null,
    ...overrides,
  };
}

function view(items: PlaylistItemView[] = [item(1), item(2), item(3)]): PlaylistView {
  return {
    id: "pl-1",
    sourceUrl: URL,
    title: "Open Movies",
    extractor: "Example",
    thumbnail: null,
    entryCount: items.length,
    createdAt: "2026-12-28T10:00:00Z",
    updatedAt: "2026-12-28T10:00:00Z",
    items,
  };
}

const EXTRACTED: MediaExtractionResult = {
  title: "Open Movies",
  thumbnail: null,
  duration: null,
  webpageUrl: URL,
  extractor: "Example",
  uploader: null,
  formats: [],
  subtitles: [],
  playlist: { title: "Open Movies", count: 3, entries: [] },
};

async function openPlaylist(user: ReturnType<typeof userEvent.setup>) {
  useNavigationStore.setState({ view: "capture" });
  render(<App />);
  await screen.findByRole("heading", { level: 1, name: "Media Capture" });
  await user.type(screen.getByLabelText("Media page URL"), `${URL}{Enter}`);
  return screen.findByRole("region", { name: "Playlist Open Movies" });
}

describe("Playlist batch download", () => {
  it("imports a fetched playlist and lists every entry with selection controls", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(EXTRACTED);
    vi.mocked(importPlaylist).mockResolvedValue(view());
    const panel = await openPlaylist(user);

    expect(importPlaylist).toHaveBeenCalledWith(URL, false);
    const list = within(panel).getByRole("list", { name: "Playlist entries" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(within(list).getByText("10m 1s")).toBeInTheDocument();
    expect(within(panel).getByText("3 of 3 selected")).toBeInTheDocument();

    await user.click(within(panel).getByRole("checkbox", { name: "Tears of Steel" }));
    expect(within(panel).getByText("2 of 3 selected")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Select none" }));
    expect(within(panel).getByRole("button", { name: /Download selected \(0\)/ })).toBeDisabled();
    await user.click(within(panel).getByRole("button", { name: "Select all" }));
    expect(within(panel).getByRole("button", { name: /Download selected \(3\)/ })).toBeEnabled();
  });

  it("downloads the selection with one quality and template, then shows per-entry status", async () => {
    const user = userEvent.setup();
    const backend = installBackend();
    vi.mocked(extractMedia).mockResolvedValue(EXTRACTED);
    vi.mocked(importPlaylist).mockResolvedValue(view());
    vi.mocked(downloadPlaylist).mockResolvedValue({
      queued: [{ entryId: "e1", downloadId: ID(1) }],
      skipped: [{ entryId: "e3", reason: "alreadyDownloaded" }],
      failed: [],
    });
    vi.mocked(getPlaylist).mockResolvedValue(
      view([
        item(1, { downloadId: ID(1) }),
        item(2, { selected: false }),
        item(3, { skipReason: "alreadyDownloaded" }),
      ]),
    );
    const panel = await openPlaylist(user);

    await user.click(within(panel).getByRole("checkbox", { name: "Tears of Steel" }));
    await user.selectOptions(within(panel).getByLabelText("Quality"), "max720");
    const template = within(panel).getByLabelText("File names");
    await user.clear(template);
    await user.type(template, "{{title} [[{{id}]");
    expect(within(panel).getByText("e.g. “Sintel [e1]”")).toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: /Download selected \(2\)/ }));
    expect(downloadPlaylist).toHaveBeenCalledWith({
      playlistId: "pl-1",
      entryIds: ["e1", "e3"],
      profile: "max720",
      nameTemplate: "{title} [{id}]",
      subfolder: true,
      skipExisting: true,
    });
    expect(
      await within(panel).findByText(/Queued 1 · skipped 1 \(already downloaded\)/),
    ).toBeInTheDocument();
    expect(within(panel).getByText("Skipped: already downloaded")).toBeInTheDocument();

    act(() => {
      backend.emitTask(
        makeTask({
          id: ID(1),
          status: "downloading",
          speedBps: 10,
          connections: 1,
          downloadedBytes: 500,
          totalBytes: 1000,
        }),
      );
    });
    expect(within(panel).getByText("Downloading 50%")).toBeInTheDocument();
    expect(
      within(panel).getByText(/0 of 1 downloaded · 1 in progress · 1 skipped/),
    ).toBeInTheDocument();

    act(() => {
      backend.emitTask(
        makeTask({ id: ID(1), status: "completed", completedAt: "2026-12-28T11:00:00Z" }),
      );
    });
    expect(within(panel).getByText("Downloaded")).toBeInTheDocument();
    expect(within(panel).getByRole("progressbar", { name: "Playlist progress" })).toHaveAttribute(
      "aria-valuenow",
      "100",
    );
  });

  it("reports failed entries without hiding the ones that queued", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(EXTRACTED);
    vi.mocked(importPlaylist).mockResolvedValue(view());
    vi.mocked(downloadPlaylist).mockResolvedValue({
      queued: [
        { entryId: "e1", downloadId: ID(1) },
        { entryId: "e2", downloadId: ID(2) },
      ],
      skipped: [],
      failed: [{ entryId: "e3", message: "The destination folder isn't writable." }],
    });
    vi.mocked(getPlaylist).mockResolvedValue(view());
    const panel = await openPlaylist(user);

    await user.click(within(panel).getByRole("button", { name: "Download all" }));
    expect(await within(panel).findByText(/Queued 2 · 1 failed/)).toBeInTheDocument();
    expect(
      within(panel).getByText("Cosmos Laundromat: The destination folder isn't writable."),
    ).toBeInTheDocument();
  });

  it("blocks invalid naming templates", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(EXTRACTED);
    vi.mocked(importPlaylist).mockResolvedValue(view());
    const panel = await openPlaylist(user);

    const template = within(panel).getByLabelText("File names");
    await user.clear(template);
    await user.type(template, "../x");
    expect(template).toHaveAttribute("aria-invalid", "true");
    expect(within(panel).getByRole("button", { name: /Download selected/ })).toBeDisabled();
    expect(within(panel).getByRole("button", { name: "Download all" })).toBeDisabled();
  });

  it("reopens a stored playlist from the recent list", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(listPlaylists).mockResolvedValue([
      {
        id: "pl-1",
        title: "Open Movies",
        sourceUrl: URL,
        thumbnail: null,
        entryCount: 3,
        queuedCount: 1,
        updatedAt: "2026-12-28T10:00:00Z",
      },
    ]);
    vi.mocked(getPlaylist).mockResolvedValue(view());
    useNavigationStore.setState({ view: "capture" });
    render(<App />);

    await user.click(await screen.findByRole("button", { name: /Open Movies.*1 of 3 added/ }));
    expect(getPlaylist).toHaveBeenCalledWith("pl-1");
    expect(await screen.findByRole("region", { name: "Playlist Open Movies" })).toBeInTheDocument();
    expect(extractMedia).not.toHaveBeenCalled();
  });

  it("saves playlist defaults in Settings and uses them for new batches", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(updatePlaylistDefaults).mockImplementation((d) => Promise.resolve(d));
    useNavigationStore.setState({ view: "settings" });
    render(<App />);
    const form = await screen.findByRole("form", { name: "Playlist defaults" });

    await user.selectOptions(within(form).getByLabelText("Default quality"), "audioMp3");
    await user.click(within(form).getByLabelText("Save each playlist in its own folder"));
    await user.click(within(form).getByRole("button", { name: "Save playlist defaults" }));
    expect(updatePlaylistDefaults).toHaveBeenCalledWith({
      profile: "audioMp3",
      nameTemplate: "{index} - {title}",
      subfolder: false,
      skipExisting: true,
      subtitles: [],
    });
    expect(await within(form).findByText("Saved")).toBeInTheDocument();
  });
});
