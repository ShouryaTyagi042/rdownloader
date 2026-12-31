import type { BridgeTask } from "@rdownloader/shared";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { fromPage, type DetectedMedia } from "@/lib/detect";
import { groupMedia, type MediaGroup } from "@/lib/groups";
import { DEFAULT_SETTINGS } from "@/lib/settings";

import { Popup, type PopupActions } from "./Popup";
import type { PopupState } from "./state";

function actions(): PopupActions {
  return {
    scan: vi.fn(() => Promise.resolve()),
    download: vi.fn(() => Promise.resolve()),
    control: vi.fn(() => Promise.resolve()),
    enableDetection: vi.fn(() => Promise.resolve()),
    reconnect: vi.fn(() => Promise.resolve()),
    capture: vi.fn(() => Promise.resolve()),
    scanAll: vi.fn(() => Promise.resolve()),
    downloadAll: vi.fn(() => Promise.resolve()),
    saveSettings: vi.fn(() => Promise.resolve()),
  };
}

function media(...urls: string[]): MediaGroup[] {
  return groupMedia(urls.map((url) => fromPage(url)).filter((m): m is DetectedMedia => m !== null));
}

function state(overrides: Partial<PopupState> = {}): PopupState {
  return {
    status: "connected",
    detection: true,
    settings: DEFAULT_SETTINGS,
    media: [],
    allTabs: [],
    downloads: [],
    lastError: null,
    ...overrides,
  };
}

const task = (overrides: Partial<BridgeTask> = {}): BridgeTask => ({
  id: "00000000-0000-4000-8000-000000000001",
  url: "https://e.com/clip.mp4",
  filename: "clip.mp4",
  status: "downloading",
  downloadedBytes: 512,
  totalBytes: 1024,
  speedBps: 256,
  ...overrides,
});

async function openPage(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("tab", { name: "This page" }));
}

describe("Popup", () => {
  it("opens on all tabs", () => {
    render(<Popup state={state()} actions={actions()} />);
    expect(screen.getByRole("tab", { name: /All tabs/ })).toHaveAttribute("aria-selected", "true");
  });

  it("shows a loading state before the first snapshot", () => {
    render(<Popup state={null} actions={actions()} />);
    expect(screen.getByRole("status")).toHaveTextContent("Loading");
  });

  it("explains how to install a missing native host", () => {
    render(<Popup state={state({ status: "host-missing" })} actions={actions()} />);
    expect(screen.getByText(/register-native-host\.sh/)).toBeInTheDocument();
  });

  it("offers a retry when the app is closed", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ status: "app-offline" })} actions={a} />);
    expect(screen.getByText("RDownloader isn't running")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Retry/ }));
    expect(a.reconnect).toHaveBeenCalled();
  });

  it("downloads selected media and keeps streams unselectable", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(
      <Popup
        state={state({
          media: media("https://e.com/a.mp4", "https://e.com/b.mp3", "https://e.com/live.m3u8"),
        })}
        actions={a}
      />,
    );
    await openPage(user);
    expect(screen.getByText("On this page (2)")).toBeInTheDocument();
    expect(screen.getByLabelText("Select live.m3u8")).toBeDisabled();
    expect(screen.getByText(/open in the app to choose a format/)).toBeInTheDocument();

    await user.click(screen.getByLabelText("Select a.mp4"));
    await user.click(screen.getByRole("button", { name: "Download selected (1)" }));
    expect(a.download).toHaveBeenCalledWith([{ url: "https://e.com/a.mp4", filename: "a.mp4" }]);
  });

  it("selects all downloadable items", async () => {
    const user = userEvent.setup();
    render(
      <Popup
        state={state({ media: media("https://e.com/a.mp4", "https://e.com/b.zip") })}
        actions={actions()}
      />,
    );
    await openPage(user);
    await user.click(screen.getByRole("button", { name: "Select all" }));
    expect(screen.getByRole("button", { name: "Download selected (2)" })).toBeEnabled();
  });

  it("offers to turn on automatic detection", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ detection: false })} actions={a} />);
    await openPage(user);
    await user.click(screen.getByRole("button", { name: "Turn on" }));
    expect(a.enableDetection).toHaveBeenCalled();
  });

  it("shows active downloads with progress and controls", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ downloads: [task()] })} actions={a} />);
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
    expect(screen.getByText(/512 B of 1.0 KB · 256 B\/s/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Pause clip.mp4" }));
    expect(a.control).toHaveBeenCalledWith("pause", task().id);
  });

  it("links a failed download to the page it came from", () => {
    const failed = task({
      status: "failed",
      error: { code: "aria2:22", message: "status=403" },
      pageUrl: "https://example.com/videos/1",
    });
    render(<Popup state={state({ downloads: [failed] })} actions={actions()} />);
    expect(screen.getByRole("link", { name: /Open source page/ })).toHaveAttribute(
      "href",
      "https://example.com/videos/1",
    );
  });

  it("shows errors from failed actions", async () => {
    const user = userEvent.setup();
    const a = actions();
    vi.mocked(a.scan).mockRejectedValue(new Error("Cannot access a chrome:// URL"));
    render(<Popup state={state()} actions={a} />);
    await openPage(user);
    await user.click(screen.getByRole("button", { name: /Scan page/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("chrome:// URL");
  });

  it("sends the page or a stream to Media Capture", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ media: media("https://e.com/live.m3u8") })} actions={a} />);
    await openPage(user);
    await user.click(screen.getByRole("button", { name: "Open in app" }));
    expect(a.capture).toHaveBeenCalledWith("https://e.com/live.m3u8");
    await user.click(screen.getByRole("button", { name: /Send this page to RDownloader/ }));
    expect(a.capture).toHaveBeenLastCalledWith();
  });

  it("turns on the video size filter and changes the minimum size", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state()} actions={a} />);
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(screen.getByLabelText("Only detect videos larger than"));
    expect(a.saveSettings).toHaveBeenCalledWith({ ...DEFAULT_SETTINGS, videoOnly: true });

    const size = screen.getByLabelText("Minimum video size in MB");
    await user.clear(size);
    await user.type(size, "200{Enter}");
    expect(a.saveSettings).toHaveBeenLastCalledWith({ ...DEFAULT_SETTINGS, minVideoMB: 200 });
  });

  const qualities = media(
    "https://e.com/clip_1080p.mp4",
    "https://e.com/clip_360p.mp4",
    "https://e.com/clip_720p.mp4",
  );

  it("downloads 360p by default when a video has several qualities", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ media: qualities })} actions={a} />);
    await openPage(user);
    expect(screen.getByText("On this page (1)")).toBeInTheDocument();
    expect(screen.getByLabelText("Preferred video quality")).toHaveDisplayValue("360p");
    await user.click(screen.getByLabelText("Select clip_360p.mp4"));
    await user.click(screen.getByRole("button", { name: "Download selected (1)" }));
    expect(a.download).toHaveBeenCalledWith([
      { url: "https://e.com/clip_360p.mp4", filename: "clip_360p.mp4" },
    ]);
  });

  it("downloads the quality picked for one video", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ media: qualities })} actions={a} />);
    await openPage(user);
    await user.click(screen.getByLabelText("Select clip_360p.mp4"));
    await user.selectOptions(screen.getByLabelText("Quality for clip_360p.mp4"), "720p");
    // Still selected after switching quality.
    await user.click(screen.getByRole("button", { name: "Download selected (1)" }));
    expect(a.download).toHaveBeenCalledWith([
      { url: "https://e.com/clip_720p.mp4", filename: "clip_720p.mp4" },
    ]);
  });

  it("saves the preferred quality", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state()} actions={a} />);
    await user.selectOptions(screen.getByLabelText("Preferred video quality"), "Best");
    expect(a.saveSettings).toHaveBeenCalledWith({ ...DEFAULT_SETTINGS, quality: "best" });
  });

  it("rejects a minimum size that isn't a whole number", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state()} actions={a} />);
    await user.click(screen.getByRole("button", { name: "Settings" }));
    const size = screen.getByLabelText("Minimum video size in MB");
    await user.clear(size);
    await user.type(size, "0{Enter}");
    expect(screen.getByText(/whole number from 1/)).toBeInTheDocument();
    expect(a.saveSettings).not.toHaveBeenCalled();
  });

  const allTabs = [
    { tabId: 1, title: "Videos one", media: media("https://e.com/a.mp4") },
    {
      tabId: 2,
      title: "Videos two",
      media: media("https://f.com/b.mp4", "https://f.com/live.m3u8"),
    },
  ];

  it("scans all tabs and downloads everything to the default folder", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ allTabs })} actions={a} />);
    await user.click(screen.getByRole("tab", { name: /All tabs/ }));
    expect(a.scanAll).toHaveBeenCalled();
    expect(screen.getByRole("group", { name: "Videos two" })).toBeInTheDocument();
    expect(screen.getByText("Files go to your default download folder.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Download all (2)" }));
    expect(a.downloadAll).toHaveBeenCalledWith(
      [
        { url: "https://e.com/a.mp4", filename: "a.mp4", tabId: 1 },
        { url: "https://f.com/b.mp4", filename: "b.mp4", tabId: 2 },
      ],
      undefined,
    );
  });

  it("downloads tabs into a new subfolder when asked", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ allTabs })} actions={a} />);
    await user.click(screen.getByRole("tab", { name: /All tabs/ }));
    await user.click(screen.getByLabelText("Save in a new subfolder"));
    expect(a.saveSettings).toHaveBeenCalledWith({ ...DEFAULT_SETTINGS, subfolder: true });
    const name = screen.getByLabelText("Subfolder name");
    expect((name as HTMLInputElement).value).toMatch(/^Tabs \d{4}-\d{2}-\d{2}/);

    await user.clear(name);
    await user.type(name, "../escape");
    expect(screen.getByRole("button", { name: "Download all (2)" })).toBeDisabled();

    await user.clear(name);
    await user.type(name, "Lectures");
    await user.click(screen.getByLabelText("Select a.mp4"));
    await user.click(screen.getByRole("button", { name: "Download selected (1)" }));
    expect(a.downloadAll).toHaveBeenCalledWith(
      [{ url: "https://f.com/b.mp4", filename: "b.mp4", tabId: 2 }],
      "Lectures",
    );
  });

  it("remembers that batches go into a subfolder", () => {
    const settings = { ...DEFAULT_SETTINGS, subfolder: true };
    render(<Popup state={state({ allTabs, settings })} actions={actions()} />);
    expect(screen.getByLabelText("Save in a new subfolder")).toBeChecked();
    expect(screen.getByLabelText("Subfolder name")).toBeInTheDocument();
  });

  it("asks for site access before scanning all tabs", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ detection: false })} actions={a} />);
    await user.click(screen.getByRole("tab", { name: /All tabs/ }));
    expect(a.scanAll).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Allow and scan all tabs" }));
    expect(a.enableDetection).toHaveBeenCalled();
    expect(a.scanAll).toHaveBeenCalled();
  });
});
