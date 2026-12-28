import type { LibraryPage } from "@rdownloader/shared";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import {
  CommandError,
  listLibrary,
  openDownload,
  rescanLibrary,
  revealDownload,
  setLibraryCategory,
} from "@/lib/ipc/commands";
import { useNavigationStore } from "@/stores/navigation-store";
import { emptyLibraryPage, installBackend, makeLibraryItem } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

const MOVIE = makeLibraryItem();
const SONG = makeLibraryItem({
  id: "00000000-0000-4000-8000-0000000000a2",
  title: "Morning Show Podcast",
  filename: "Morning Show Podcast.mp3",
  category: "podcast",
  duration: 1800,
  width: null,
  height: null,
  hasThumbnail: false,
  duplicateCount: 1,
});
const GONE = makeLibraryItem({
  id: "00000000-0000-4000-8000-0000000000a3",
  title: "Old Clip",
  filename: "Old Clip.mp4",
  missing: true,
});

function page(overrides: Partial<LibraryPage> = {}): LibraryPage {
  const base = emptyLibraryPage();
  return {
    ...base,
    items: [MOVIE, SONG, GONE],
    total: 3,
    counts: { ...base.counts, all: 3, video: 2, podcast: 1, duplicates: 1 },
    recent: [MOVIE, SONG],
    ...overrides,
  };
}

async function openLibrary() {
  useNavigationStore.setState({ view: "library" });
  render(<App />);
  return screen.findByRole("region", { name: "Library items" });
}

describe("Library screen", () => {
  it("shows items with metadata, thumbnails, badges and recent downloads", async () => {
    installBackend();
    vi.mocked(listLibrary).mockResolvedValue(page());
    const grid = await openLibrary();

    const movie = within(grid).getByRole("listitem", { name: "Big Buck Bunny" });
    expect(within(movie).getByText("9m 56s · 1080p · MP4 · 324 MB")).toBeInTheDocument();
    const img = movie.querySelector("img");
    expect(img?.getAttribute("src")).toMatch(
      /^thumb:\/\/localhost\/00000000-0000-4000-8000-0000000000a1\.jpg\?v=/,
    );
    const song = within(grid).getByRole("listitem", { name: "Morning Show Podcast" });
    expect(within(song).getByText("Podcast")).toBeInTheDocument();
    expect(within(song).getByText("1 duplicate")).toBeInTheDocument();
    expect(song.querySelector("img")).toBeNull();
    const gone = within(grid).getByRole("listitem", { name: "Old Clip" });
    expect(within(gone).getByText("File missing")).toBeInTheDocument();
    expect(within(gone).getByRole("button", { name: "Show Old Clip in Finder" })).toBeDisabled();

    const recent = screen.getByRole("region", { name: "Recently downloaded" });
    expect(within(recent).getAllByRole("listitem")).toHaveLength(2);
    // Empty categories are hidden.
    const filters = screen.getByRole("toolbar", { name: "Filter by type" });
    expect(within(filters).getByRole("button", { name: /Videos 2/ })).toBeInTheDocument();
    expect(within(filters).queryByRole("button", { name: /Images/ })).toBeNull();
  });

  it("searches, filters by type or duplicates, and sorts", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(listLibrary).mockResolvedValue(page());
    await openLibrary();

    await user.click(screen.getByRole("button", { name: /Podcasts 1/ }));
    expect(listLibrary).toHaveBeenLastCalledWith({ category: "podcast", sort: "recent" });
    await user.click(screen.getByRole("button", { name: /Duplicates 1/ }));
    expect(listLibrary).toHaveBeenLastCalledWith({ duplicatesOnly: true, sort: "recent" });
    await user.click(screen.getByRole("button", { name: /All 3/ }));
    await user.selectOptions(screen.getByLabelText("Sort by"), "size");
    expect(listLibrary).toHaveBeenLastCalledWith({ sort: "size" });

    vi.mocked(listLibrary).mockResolvedValue(page({ items: [], total: 0, recent: [MOVIE] }));
    await user.type(screen.getByLabelText("Search library"), "bunny");
    expect(await screen.findByText("Nothing matches “bunny”.")).toBeInTheDocument();
    expect(listLibrary).toHaveBeenLastCalledWith({ search: "bunny", sort: "size" });
    expect(screen.queryByRole("region", { name: "Recently downloaded" })).toBeNull();
  });

  it("opens, reveals and recategorises items, reporting failures", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(listLibrary).mockResolvedValue(page());
    vi.mocked(openDownload).mockResolvedValue(undefined);
    vi.mocked(revealDownload).mockRejectedValue(
      new CommandError({ code: "NOT_FOUND", message: "The file is gone." }),
    );
    vi.mocked(setLibraryCategory).mockResolvedValue(MOVIE);
    const grid = await openLibrary();
    const movie = within(grid).getByRole("listitem", { name: "Big Buck Bunny" });

    await user.click(within(movie).getByRole("button", { name: "Open Big Buck Bunny" }));
    expect(openDownload).toHaveBeenCalledWith(MOVIE.id);
    await user.click(within(movie).getByRole("button", { name: "Show Big Buck Bunny in Finder" }));
    expect(await screen.findByText("The file is gone.")).toBeInTheDocument();

    await user.click(
      within(movie).getByRole("button", { name: "More actions for Big Buck Bunny" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Mark as course" }));
    expect(setLibraryCategory).toHaveBeenCalledWith(MOVIE.id, "course");
  });

  it("reloads when the backend reports changes and explains missing tools", async () => {
    const backend = installBackend();
    vi.mocked(listLibrary).mockResolvedValue(page({ pending: 2, toolsAvailable: false }));
    await openLibrary();
    expect(screen.getByRole("status")).toHaveTextContent("Reading metadata for 2 items…");
    expect(screen.getByRole("alert")).toHaveTextContent("FFmpeg wasn’t found");

    vi.mocked(rescanLibrary).mockResolvedValue(2);
    const calls = vi.mocked(listLibrary).mock.calls.length;
    vi.useFakeTimers({ shouldAdvanceTime: true });
    act(() => {
      backend.emitLibrary(null);
      backend.emitLibrary(MOVIE.id);
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    vi.useRealTimers();
    expect(vi.mocked(listLibrary).mock.calls.length).toBe(calls + 1);
  });

  it("shows an empty state before anything is downloaded", async () => {
    installBackend();
    useNavigationStore.setState({ view: "library" });
    render(<App />);
    expect(await screen.findByText("Your library is empty")).toBeInTheDocument();
  });
});
