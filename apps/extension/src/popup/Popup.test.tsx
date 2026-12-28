import type { BridgeTask } from "@rdownloader/shared";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { fromPage, type DetectedMedia } from "@/lib/detect";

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
  };
}

function media(url: string): DetectedMedia {
  const m = fromPage(url);
  if (!m) throw new Error(`not media: ${url}`);
  return m;
}

function state(overrides: Partial<PopupState> = {}): PopupState {
  return {
    status: "connected",
    detection: true,
    media: [],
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

describe("Popup", () => {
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
          media: [
            media("https://e.com/a.mp4"),
            media("https://e.com/b.mp3"),
            media("https://e.com/live.m3u8"),
          ],
        })}
        actions={a}
      />,
    );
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
        state={state({ media: [media("https://e.com/a.mp4"), media("https://e.com/b.zip")] })}
        actions={actions()}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Select all" }));
    expect(screen.getByRole("button", { name: "Download selected (2)" })).toBeEnabled();
  });

  it("offers to turn on automatic detection", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ detection: false })} actions={a} />);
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

  it("shows errors from failed actions", async () => {
    const user = userEvent.setup();
    const a = actions();
    vi.mocked(a.scan).mockRejectedValue(new Error("Cannot access a chrome:// URL"));
    render(<Popup state={state()} actions={a} />);
    await user.click(screen.getByRole("button", { name: /Scan page/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("chrome:// URL");
  });

  it("sends the page or a stream to Media Capture", async () => {
    const user = userEvent.setup();
    const a = actions();
    render(<Popup state={state({ media: [media("https://e.com/live.m3u8")] })} actions={a} />);
    await user.click(screen.getByRole("button", { name: "Open in app" }));
    expect(a.capture).toHaveBeenCalledWith("https://e.com/live.m3u8");
    await user.click(screen.getByRole("button", { name: /Send this page to RDownloader/ }));
    expect(a.capture).toHaveBeenLastCalledWith();
  });
});
