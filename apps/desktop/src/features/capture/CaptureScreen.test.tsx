import type { MediaExtractionResult } from "@rdownloader/shared";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import { CommandError, addDownload, extractMedia, getMediaHealth } from "@/lib/ipc/commands";
import { useNavigationStore } from "@/stores/navigation-store";
import { installBackend, makeTask } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

const VIDEO: MediaExtractionResult = {
  title: "Big Buck Bunny",
  thumbnail: "https://i.example/bbb.jpg",
  duration: 596,
  webpageUrl: "https://video.example/watch?v=bbb",
  extractor: "Example",
  uploader: "Blender",
  formats: [
    {
      id: "140",
      kind: "audioOnly",
      ext: "m4a",
      width: null,
      height: null,
      fps: null,
      vcodec: null,
      acodec: "mp4a.40.2",
      tbr: 128,
      filesize: 9_000_000,
      filesizeIsEstimate: false,
      note: null,
    },
    {
      id: "137",
      kind: "videoOnly",
      ext: "mp4",
      width: 1920,
      height: 1080,
      fps: 24,
      vcodec: "avc1.640028",
      acodec: null,
      tbr: 3000,
      filesize: 200_000_000,
      filesizeIsEstimate: false,
      note: null,
    },
    {
      id: "18",
      kind: "muxed",
      ext: "mp4",
      width: 640,
      height: 360,
      fps: 24,
      vcodec: "avc1",
      acodec: "mp4a",
      tbr: 500,
      filesize: null,
      filesizeIsEstimate: true,
      note: null,
    },
  ],
  subtitles: [
    { language: "en", name: "English", automatic: false },
    { language: "de", name: "German", automatic: true },
  ],
  playlist: null,
};

async function openCapture() {
  useNavigationStore.setState({ view: "capture" });
  render(<App />);
  return screen.findByRole("heading", { level: 1, name: "Media Capture" });
}

async function fetchUrl(user: ReturnType<typeof userEvent.setup>, url: string) {
  await user.type(screen.getByLabelText("Media page URL"), `${url}{Enter}`);
}

describe("Media Capture", () => {
  it("fetches a page and shows its preview and qualities", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(VIDEO);
    await openCapture();

    await fetchUrl(user, "https://video.example/watch?v=bbb");

    expect(extractMedia).toHaveBeenCalledWith("https://video.example/watch?v=bbb");
    expect(await screen.findByRole("heading", { name: "Big Buck Bunny" })).toBeInTheDocument();
    expect(screen.getByText("Blender · 9m 56s · Example")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Best available/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /1080p/ })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /360p/ })).toBeInTheDocument();
  });

  it("downloads the chosen quality with subtitles and metadata", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(VIDEO);
    vi.mocked(addDownload).mockResolvedValue(makeTask({ kind: "media", title: "Big Buck Bunny" }));
    await openCapture();
    await fetchUrl(user, "https://video.example/watch?v=bbb");

    await user.click(await screen.findByRole("radio", { name: /1080p/ }));
    await user.click(screen.getByRole("checkbox", { name: "English" }));
    await user.click(screen.getByRole("button", { name: "Download" }));

    expect(addDownload).toHaveBeenCalledWith({
      url: "https://video.example/watch?v=bbb",
      media: { format: "137+140", subtitles: ["en"] },
      mediaInfo: expect.objectContaining({
        title: "Big Buck Bunny",
        height: 1080,
        duration: 596,
      }) as unknown,
      queuePosition: "back",
    });
    expect(await screen.findByText(/Added “Big Buck Bunny” to Downloads/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "View" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Downloads" })).toBeInTheDocument();
  });

  it("downloads audio only as MP3", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValue(VIDEO);
    vi.mocked(addDownload).mockResolvedValue(makeTask());
    await openCapture();
    await fetchUrl(user, "https://video.example/watch?v=bbb");

    await user.click(await screen.findByRole("radio", { name: "Audio only" }));
    await user.click(screen.getByRole("radio", { name: /MP3/ }));
    await user.click(screen.getByRole("button", { name: "Add paused" }));

    expect(addDownload).toHaveBeenCalledWith(
      expect.objectContaining({
        media: { format: "ba/b", audioFormat: "mp3", subtitles: [] },
        startPaused: true,
      }),
    );
  });

  it("explains extraction failures by category", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockRejectedValue(
      new CommandError({
        code: "EXTRACTION",
        message: "This media is protected by DRM.",
        reason: "drm",
      }),
    );
    await openCapture();
    await fetchUrl(user, "https://stream.example/film");

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("protected by DRM");
    expect(alert).toHaveTextContent("can't be downloaded. This is intentional");
  });

  it("lists playlist entries and opens one", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(extractMedia).mockResolvedValueOnce({
      ...VIDEO,
      title: "Open Movies",
      formats: [],
      subtitles: [],
      playlist: {
        title: "Open Movies",
        count: 2,
        entries: [
          {
            id: "a",
            url: "https://video.example/watch?v=a",
            title: "Sintel",
            duration: 888,
            thumbnail: null,
          },
          {
            id: "b",
            url: "https://video.example/watch?v=b",
            title: "Tears of Steel",
            duration: 734,
            thumbnail: null,
          },
        ],
      },
    });
    vi.mocked(extractMedia).mockResolvedValueOnce(VIDEO);
    await openCapture();
    await fetchUrl(user, "https://video.example/playlist?list=1");

    expect(await screen.findByText(/Playlist · 2 items/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Open Sintel" }));
    expect(extractMedia).toHaveBeenLastCalledWith("https://video.example/watch?v=a");
    expect(await screen.findByRole("heading", { name: "Big Buck Bunny" })).toBeInTheDocument();
  });

  it("opens links sent from the browser extension", async () => {
    const backend = installBackend();
    vi.mocked(extractMedia).mockResolvedValue(VIDEO);
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Downloads" });

    await act(async () => {
      backend.emitCapture("https://video.example/watch?v=bbb");
      await Promise.resolve();
    });

    expect(
      await screen.findByRole("heading", { level: 1, name: "Media Capture" }),
    ).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Big Buck Bunny" })).toBeInTheDocument();
    expect(extractMedia).toHaveBeenCalledWith("https://video.example/watch?v=bbb");
  });

  it("warns when yt-dlp is missing", async () => {
    installBackend();
    vi.mocked(getMediaHealth).mockResolvedValue({
      state: "unavailable",
      reason: "yt-dlp was not found.",
    });
    await openCapture();
    expect(await screen.findByRole("alert")).toHaveTextContent("yt-dlp was not found");
  });
});
