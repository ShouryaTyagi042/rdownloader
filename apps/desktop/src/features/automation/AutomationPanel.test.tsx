import type { DownloadRule } from "@rdownloader/shared";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { App } from "@/app/App";
import {
  CommandError,
  addDownload,
  deleteRule,
  listRules,
  listSchedules,
  reorderRules,
  saveRule,
  saveSchedule,
  updateAutomationSettings,
} from "@/lib/ipc/commands";
import { pickFolder } from "@/lib/ipc/dialog";
import { useNavigationStore } from "@/stores/navigation-store";
import { automationStatus, installBackend, makeTask } from "@/test/backend";

vi.mock("@/lib/ipc/commands");
vi.mock("@/lib/ipc/events");
vi.mock("@/lib/ipc/dialog");

const PDFS: DownloadRule = {
  id: "r1",
  name: "PDFs → Documents",
  enabled: true,
  conditions: { domains: [], extensions: ["pdf"], categories: [] },
  actions: { folder: "/Users/me/Documents", skipIfExists: false },
};
const SITE: DownloadRule = {
  id: "r2",
  name: "Example site",
  enabled: true,
  conditions: { domains: ["example.com"], extensions: [], categories: [] },
  actions: { folder: "/Users/me/Example", skipIfExists: false },
};

async function openAutomation() {
  useNavigationStore.setState({ view: "settings" });
  render(<App />);
  return screen.findByRole("form", { name: "Automation" });
}

describe("Rules and automation settings", () => {
  it("creates a rule from a preset with a chosen folder", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(pickFolder).mockResolvedValue("/Users/me/Documents");
    vi.mocked(saveRule).mockImplementation((r) => Promise.resolve({ ...r, id: "new" }));
    await openAutomation();

    await user.click(screen.getByRole("button", { name: "PDFs → Documents" }));
    const editor = await screen.findByRole("form", { name: "Edit rule" });
    expect(within(editor).getByDisplayValue("pdf")).toBeInTheDocument();
    await user.click(within(editor).getByRole("button", { name: /Choose/ }));
    await user.type(within(editor).getByLabelText("Speed limit (KB/s)"), "200");
    await user.selectOptions(within(editor).getByLabelText("Priority"), "high");
    vi.mocked(listRules).mockResolvedValue([{ ...PDFS, id: "new" }]);
    await user.click(within(editor).getByRole("button", { name: "Save rule" }));

    expect(saveRule).toHaveBeenCalledWith({
      id: "",
      name: "PDFs → Documents",
      enabled: true,
      conditions: { domains: [], extensions: ["pdf"], categories: [] },
      actions: {
        skipIfExists: false,
        folder: "/Users/me/Documents",
        priority: "high",
        speedLimitBps: 204_800,
      },
    });
    expect(await screen.findByRole("list", { name: "Download rules" })).toHaveTextContent(
      "PDFs → Documents",
    );
  });

  it("toggles, reorders and deletes rules, and shows validation errors", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(listRules).mockResolvedValue([PDFS, SITE]);
    vi.mocked(saveRule).mockImplementation((r) => Promise.resolve(r));
    vi.mocked(reorderRules).mockResolvedValue([SITE, PDFS]);
    vi.mocked(deleteRule).mockResolvedValue(undefined);
    await openAutomation();
    const list = screen.getByRole("list", { name: "Download rules" });

    vi.mocked(listRules).mockResolvedValue([{ ...PDFS, enabled: false }, SITE]);
    await user.click(within(list).getByRole("switch", { name: "Enable PDFs → Documents" }));
    expect(saveRule).toHaveBeenLastCalledWith({ ...PDFS, enabled: false });

    await user.click(within(list).getByRole("button", { name: "Move Example site up" }));
    expect(reorderRules).toHaveBeenCalledWith(["r2", "r1"]);
    expect(within(list).getAllByRole("listitem")[0]).toHaveTextContent("Example site");

    await user.click(within(list).getByRole("button", { name: "Delete Example site" }));
    expect(deleteRule).toHaveBeenCalledWith("r2");

    vi.mocked(saveRule).mockRejectedValue(
      new CommandError({
        code: "VALIDATION",
        message: "rule “PDFs → Documents” doesn't do anything",
      }),
    );
    await user.click(screen.getByRole("button", { name: "Edit PDFs → Documents" }));
    const editor = await screen.findByRole("form", { name: "Edit rule" });
    await user.click(within(editor).getByRole("button", { name: "Save rule" }));
    expect(await within(editor).findByRole("alert")).toHaveTextContent("doesn't do anything");
  });

  it("adds a bandwidth schedule for weekday working hours", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(saveSchedule).mockImplementation((s) => Promise.resolve({ ...s, id: "s1" }));
    await openAutomation();

    await user.click(screen.getByRole("button", { name: "New schedule" }));
    const editor = await screen.findByRole("form", { name: "Edit schedule" });
    await user.click(within(editor).getByRole("button", { name: "Fri" }));
    const limit = within(editor).getByLabelText("Limit (KB/s)");
    await user.clear(limit);
    await user.type(limit, "256");
    vi.mocked(listSchedules).mockResolvedValue([
      {
        id: "s1",
        name: "Work hours",
        enabled: true,
        days: [0, 1, 2, 3],
        startMinute: 540,
        endMinute: 1080,
        limitBps: 262_144,
      },
    ]);
    await user.click(within(editor).getByRole("button", { name: "Save schedule" }));
    expect(saveSchedule).toHaveBeenCalledWith({
      id: "",
      name: "Work hours",
      enabled: true,
      days: [0, 1, 2, 3],
      startMinute: 540,
      endMinute: 1080,
      limitBps: 262_144,
    });
    expect(await screen.findByText("Mon–Thu 09:00–18:00 · 256 KB/s")).toBeInTheDocument();
  });

  it("saves automation settings", async () => {
    const user = userEvent.setup();
    installBackend();
    vi.mocked(updateAutomationSettings).mockImplementation((s) => Promise.resolve(s));
    const form = await openAutomation();
    await user.click(within(form).getByLabelText(/Pause downloads while offline/));
    const retries = within(form).getByLabelText("Automatic retries");
    await user.clear(retries);
    await user.type(retries, "3");
    await user.click(within(form).getByRole("button", { name: "Save automation settings" }));
    expect(updateAutomationSettings).toHaveBeenCalledWith(
      expect.objectContaining({ pauseWhenOffline: false, maxRetries: 3 }),
    );
    expect(await within(form).findByText("Saved")).toBeInTheDocument();
  });
});

describe("Automation in Downloads", () => {
  it("shows offline, low-disk, schedule and recovery notices", async () => {
    const user = userEvent.setup();
    const backend = installBackend();
    useNavigationStore.setState({ view: "downloads" });
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Downloads" });
    backend.emitAutomation(
      automationStatus({
        online: false,
        lowDisk: [
          {
            path: "/Volumes/Ext",
            freeBytes: 200 * 1024 * 1024,
            thresholdBytes: 1024 * 1024 * 1024,
          },
        ],
        scheduleLimitBps: 512 * 1024,
        activeSchedule: "Work hours",
        recoveredAfterCrash: true,
        recoveredDownloads: 2,
      }),
    );
    expect(await screen.findByText(/You’re offline/)).toBeInTheDocument();
    expect(screen.getByText(/Low disk space: 200 MB free/)).toBeInTheDocument();
    expect(screen.getByText("Speed limited to 512 KB/s by “Work hours”.")).toBeInTheDocument();
    expect(screen.getByText(/2 unfinished downloads were resumed/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText(/didn’t close properly/)).toBeNull();
  });

  it("explains planned retries, scheduled starts and rules on rows", async () => {
    installBackend({
      tasks: [
        makeTask({
          id: "00000000-0000-4000-8000-000000000011",
          filename: "flaky.bin",
          status: "failed",
          error: { code: "aria2:6", message: "Network problem." },
          retry: { attempt: 2, maxAttempts: 5, at: new Date(Date.now() + 60_000).toISOString() },
        }),
        makeTask({
          id: "00000000-0000-4000-8000-000000000012",
          filename: "big.iso",
          status: "paused",
          byUser: false,
          note: "Scheduled to start Mon 28 Dec, 22:00.",
          hold: "schedule",
          scheduledAt: "2026-12-28T22:00:00Z",
          ruleName: "ISOs → Images",
        }),
      ],
    });
    useNavigationStore.setState({ view: "downloads" });
    render(<App />);
    expect(
      await screen.findByText(/Retrying automatically at .* \(attempt 2 of 5\)\./),
    ).toBeInTheDocument();
    expect(screen.getByText("Scheduled to start Mon 28 Dec, 22:00.")).toBeInTheDocument();
    expect(screen.getByText("Rule: ISOs → Images")).toBeInTheDocument();
  });

  it("offers to download a duplicate anyway, and schedules for later", async () => {
    const user = userEvent.setup();
    installBackend();
    useNavigationStore.setState({ view: "downloads" });
    render(<App />);
    await user.click(await screen.findByRole("button", { name: /Add download/ }));
    const form = await screen.findByRole("form", { name: "Add download" });
    await user.type(within(form).getByLabelText("URL"), "https://example.com/a.zip");

    vi.mocked(addDownload).mockRejectedValueOnce(
      new CommandError({
        code: "DUPLICATE",
        message: "You've already downloaded this link.",
        duplicate: {
          reason: "alreadyDownloaded",
          existingId: null,
          path: "/Users/me/Downloads/a.zip",
          message: "You've already downloaded this link.",
        },
      }),
    );
    vi.mocked(addDownload).mockResolvedValueOnce(makeTask());
    await user.click(within(form).getByText("Start later"));
    expect(within(form).getByLabelText("Start at")).not.toHaveValue("");
    await user.click(within(form).getByRole("button", { name: "Add download" }));
    expect(
      await within(form).findByText("You've already downloaded this link."),
    ).toBeInTheDocument();
    await user.click(within(form).getByRole("button", { name: "Download anyway" }));
    expect(addDownload).toHaveBeenLastCalledWith(
      expect.objectContaining({
        url: "https://example.com/a.zip",
        allowDuplicate: true,
        scheduledAt: expect.any(String) as string,
      }),
    );
  });
});
