import { describe, expect, it, vi } from "vitest";

import { NativeBridge, NativeError, type ConnectionStatus, type PortLike } from "./native-bridge";

/** In-memory stand-in for a `chrome.runtime.Port` connected to the host. */
class FakePort implements PortLike {
  sent: { id: string; type: string; payload?: unknown }[] = [];
  private messageListeners: ((m: unknown) => void)[] = [];
  private disconnectListeners: (() => void)[] = [];
  disconnected = false;
  onMessage = { addListener: (fn: (m: unknown) => void) => this.messageListeners.push(fn) };
  onDisconnect = { addListener: (fn: () => void) => this.disconnectListeners.push(fn) };
  constructor(private readonly reply: (req: { id: string; type: string }) => unknown) {}
  postMessage(message: unknown) {
    const req = message as { id: string; type: string };
    this.sent.push(req);
    const answer = this.reply(req);
    if (answer !== undefined)
      queueMicrotask(() => {
        this.emit(answer);
      });
  }
  emit(message: unknown) {
    for (const fn of this.messageListeners) fn(message);
  }
  drop() {
    for (const fn of this.disconnectListeners) fn();
  }
  disconnect() {
    this.disconnected = true;
  }
}

function setup(reply: (req: { id: string; type: string }) => unknown, lastError?: string) {
  const port = new FakePort(reply);
  const statuses: ConnectionStatus[] = [];
  const events: [string, unknown][] = [];
  const bridge = new NativeBridge(
    () => port,
    () => lastError,
    { onStatus: (s) => statuses.push(s), onEvent: (e, p) => events.push([e, p]) },
  );
  return { port, bridge, statuses, events };
}

describe("NativeBridge", () => {
  it("subscribes on open and reports connected", async () => {
    const { port, bridge, statuses } = setup((r) => ({
      type: "result",
      id: r.id,
      payload: { subscribed: true },
    }));
    expect(await bridge.open()).toBe("connected");
    expect(port.sent[0]?.type).toBe("subscribe");
    expect(statuses).toEqual(["connecting", "connected"]);
  });

  it("reports app-offline when the host says the app isn't running", async () => {
    const { bridge } = setup((r) => ({
      type: "error",
      id: r.id,
      error: { code: "APP_NOT_RUNNING", message: "closed" },
    }));
    expect(await bridge.open()).toBe("app-offline");
  });

  it("follows connection events from the host", async () => {
    const { port, bridge } = setup((r) => ({
      type: "error",
      id: r.id,
      error: { code: "APP_NOT_RUNNING", message: "x" },
    }));
    await bridge.open();
    port.emit({ type: "event", event: "connection", payload: { connected: true } });
    expect(bridge.connectionStatus).toBe("connected");
  });

  it("forwards other events", async () => {
    const { port, bridge, events } = setup((r) => ({ type: "result", id: r.id, payload: {} }));
    await bridge.open();
    port.emit({ type: "event", event: "task", payload: { id: "1" } });
    expect(events).toEqual([["task", { id: "1" }]]);
  });

  it("validates outgoing requests before sending", async () => {
    const { port, bridge } = setup((r) => ({ type: "result", id: r.id, payload: {} }));
    await bridge.open();
    await expect(bridge.addDownload({ url: "file:///etc/passwd" })).rejects.toMatchObject({
      code: "INVALID_REQUEST",
    });
    expect(port.sent.filter((m) => m.type === "addDownload")).toHaveLength(0);
  });

  it("rejects pending requests and reports host-missing when the host can't start", async () => {
    const { port, bridge, statuses } = setup(
      () => undefined,
      "Specified native messaging host not found.",
    );
    const opening = bridge.open();
    port.drop();
    await opening;
    expect(statuses.at(-1)).toBe("host-missing");
    expect(bridge.isOpen).toBe(false);
  });

  it("maps error replies to NativeError", async () => {
    const { bridge } = setup((r) =>
      r.type === "subscribe"
        ? { type: "result", id: r.id, payload: {} }
        : { type: "error", id: r.id, error: { code: "NOT_FOUND", message: "gone" } },
    );
    await bridge.open();
    const err: unknown = await bridge
      .control("pause", "00000000-0000-4000-8000-000000000001")
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(NativeError);
    expect(err).toMatchObject({ code: "NOT_FOUND" });
  });

  it("ignores malformed host messages", async () => {
    const { port, bridge, events } = setup((r) => ({ type: "result", id: r.id, payload: {} }));
    await bridge.open();
    port.emit({ type: "exec", cmd: "rm" });
    port.emit("garbage");
    expect(events).toEqual([]);
  });

  it("times out unanswered requests", async () => {
    vi.useFakeTimers();
    const { bridge } = setup((r) =>
      r.type === "subscribe" ? { type: "result", id: r.id, payload: {} } : undefined,
    );
    const open = bridge.open();
    await vi.runOnlyPendingTimersAsync();
    await open;
    const pending = bridge.listDownloads();
    const assertion = expect(pending).rejects.toMatchObject({ code: "TIMEOUT" });
    await vi.advanceTimersByTimeAsync(16_000);
    await assertion;
    vi.useRealTimers();
  });
});
