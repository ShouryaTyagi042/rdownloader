import { describe, expect, it } from "vitest";

import { authorize } from "./messages";

const ID = "aefohmbgmknbpeoekckkolagmokgddcc";
const POPUP = `chrome-extension://${ID}/popup.html`;
const download = { type: "popup.download", tabId: 1, items: [{ url: "https://e.com/a.mp4" }] };

describe("authorize", () => {
  it("accepts popup commands from the popup page", () => {
    expect(authorize(download, { id: ID, url: POPUP }, ID, POPUP)?.from).toBe("popup");
  });

  it("accepts the popup page when it is opened in a tab", () => {
    expect(authorize(download, { id: ID, url: POPUP, tab: { id: 9 } }, ID, POPUP)?.from).toBe(
      "popup",
    );
  });

  it("refuses popup commands coming from a content script (a tab)", () => {
    expect(
      authorize(download, { id: ID, url: "https://evil.example/", tab: { id: 4 } }, ID, POPUP),
    ).toBeNull();
  });

  it("accepts only page-media hints from content scripts", () => {
    const hint = {
      type: "content.pageMedia",
      pageUrl: "https://e.com/",
      items: [{ url: "https://e.com/a.mp4" }],
    };
    expect(
      authorize(hint, { id: ID, tab: { id: 4 }, url: "https://e.com/" }, ID, POPUP),
    ).toMatchObject({
      from: "content",
      tabId: 4,
    });
  });

  it("refuses other extensions and unknown pages", () => {
    expect(authorize(download, { id: "someone-else", url: POPUP }, ID, POPUP)).toBeNull();
    expect(
      authorize(download, { id: ID, url: `chrome-extension://${ID}/other.html` }, ID, POPUP),
    ).toBeNull();
    // A content script sending a page-media hint without a tab is dropped.
    expect(
      authorize(
        { type: "content.pageMedia", pageUrl: "https://e.com/", items: [] },
        { id: ID, url: "https://e.com/" },
        ID,
        POPUP,
      ),
    ).toBeNull();
  });

  it("accepts capture requests from the popup only", () => {
    const capture = { type: "popup.capture", tabId: 3, url: "https://v.example/watch?v=1" };
    expect(authorize(capture, { id: ID, url: POPUP }, ID, POPUP)?.from).toBe("popup");
    expect(
      authorize(capture, { id: ID, url: "https://evil.example/", tab: { id: 3 } }, ID, POPUP),
    ).toBeNull();
  });

  it("refuses malformed and oversized messages", () => {
    expect(
      authorize({ type: "popup.download", tabId: 1, items: [] }, { id: ID, url: POPUP }, ID, POPUP),
    ).toBeNull();
    expect(
      authorize({ type: "popup.exec", code: "x" }, { id: ID, url: POPUP }, ID, POPUP),
    ).toBeNull();
    expect(authorize({ ...download, extra: 1 }, { id: ID, url: POPUP }, ID, POPUP)).toBeNull();
  });

  it("accepts all-tab scans, batch downloads and settings from the popup", () => {
    const from = { id: ID, url: POPUP };
    expect(authorize({ type: "popup.scanAll" }, from, ID, POPUP)?.from).toBe("popup");
    const batch = {
      type: "popup.downloadAll",
      items: [{ url: "https://e.com/a.mp4", tabId: 3 }],
      subfolder: "Lectures",
    };
    expect(authorize(batch, from, ID, POPUP)?.from).toBe("popup");
    expect(
      authorize(
        {
          type: "popup.settings",
          settings: { videoOnly: true, minVideoMB: 50, quality: 360, subfolder: false },
        },
        from,
        ID,
        POPUP,
      )?.from,
    ).toBe("popup");
    // Content scripts can't start a batch.
    expect(
      authorize(batch, { id: ID, url: "https://e.com/", tab: { id: 3 } }, ID, POPUP),
    ).toBeNull();
  });

  it("refuses subfolders that leave the default folder and bad settings", () => {
    const from = { id: ID, url: POPUP };
    for (const subfolder of ["../up", "a/b", "..", ""]) {
      expect(
        authorize(
          {
            type: "popup.downloadAll",
            items: [{ url: "https://e.com/a.mp4", tabId: 1 }],
            subfolder,
          },
          from,
          ID,
          POPUP,
        ),
      ).toBeNull();
    }
    expect(
      authorize(
        {
          type: "popup.settings",
          settings: { videoOnly: true, minVideoMB: 0, quality: 360, subfolder: false },
        },
        from,
        ID,
        POPUP,
      ),
    ).toBeNull();
    expect(
      authorize(
        {
          type: "popup.settings",
          settings: { videoOnly: true, minVideoMB: 50, quality: 361, subfolder: false },
        },
        from,
        ID,
        POPUP,
      ),
    ).toBeNull();
  });
});
