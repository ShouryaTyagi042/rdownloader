/**
 * Client for the native messaging host. Owns the `connectNative` port,
 * correlates requests and replies, and reports connection state.
 */
import {
  hostEventSchemas,
  hostMessageSchema,
  requestSchema,
  type AddDownloadPayload,
} from "@rdownloader/shared";

export const HOST_NAME = "io.github.shouryatyagi042.rdownloader.host";
const REQUEST_TIMEOUT_MS = 15_000;

/** - `host-missing`: the native host isn't installed (run the registration script).
 *  - `app-offline`: the host runs but RDownloader isn't open. */
export type ConnectionStatus =
  "unknown" | "connecting" | "connected" | "app-offline" | "host-missing";

export interface PortLike {
  postMessage: (message: unknown) => void;
  disconnect: () => void;
  onMessage: { addListener: (fn: (message: unknown) => void) => void };
  onDisconnect: { addListener: (fn: () => void) => void };
}

export class NativeError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "NativeError";
  }
}

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: NativeError) => void;
  timer: ReturnType<typeof setTimeout>;
}

export interface BridgeEvents {
  onStatus: (status: ConnectionStatus) => void;
  onEvent: (event: string, payload: unknown) => void;
}

export class NativeBridge {
  private port: PortLike | null = null;
  private pending = new Map<string, Pending>();
  private seq = 0;
  private status: ConnectionStatus = "unknown";

  constructor(
    private readonly connect: () => PortLike,
    private readonly lastError: () => string | undefined,
    private readonly events: BridgeEvents,
  ) {}

  get connectionStatus(): ConnectionStatus {
    return this.status;
  }

  get isOpen(): boolean {
    return this.port !== null;
  }

  /** Opens the port (if needed), subscribes to events and checks the app is up. */
  async open(): Promise<ConnectionStatus> {
    if (!this.port) {
      this.setStatus("connecting");
      const port = this.connect();
      this.port = port;
      port.onMessage.addListener((m) => {
        this.handle(m);
      });
      port.onDisconnect.addListener(() => {
        this.handleDisconnect(port);
      });
    }
    try {
      await this.request("subscribe");
      this.setStatus("connected");
    } catch (e) {
      if (e instanceof NativeError && e.code === "APP_NOT_RUNNING") this.setStatus("app-offline");
    }
    return this.status;
  }

  close(): void {
    const port = this.port;
    this.port = null;
    port?.disconnect();
    this.failAll("DISCONNECTED", "Disconnected from RDownloader.");
    this.setStatus("unknown");
  }

  addDownload(payload: AddDownloadPayload): Promise<unknown> {
    return this.request("addDownload", payload);
  }

  control(action: "pause" | "resume" | "cancel", downloadId: string): Promise<unknown> {
    return this.request(action, { downloadId });
  }

  /** Opens a page in the app's Media Capture screen. */
  capture(url: string, pageUrl?: string): Promise<unknown> {
    return this.request("captureMedia", pageUrl ? { url, pageUrl } : { url });
  }

  listDownloads(): Promise<unknown> {
    return this.request("listDownloads");
  }

  /** Sends a validated request; resolves with the reply payload. */
  request(type: string, payload?: unknown): Promise<unknown> {
    const port = this.port;
    if (!port) return Promise.reject(new NativeError("DISCONNECTED", "Not connected."));
    this.seq += 1;
    const id = `x${String(this.seq)}`;
    const message = payload === undefined ? { id, type } : { id, type, payload };
    const valid = requestSchema.safeParse(message);
    if (!valid.success) {
      return Promise.reject(
        new NativeError("INVALID_REQUEST", valid.error.issues[0]?.message ?? "invalid"),
      );
    }
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new NativeError("TIMEOUT", "RDownloader didn't answer in time."));
      }, REQUEST_TIMEOUT_MS);
      this.pending.set(id, { resolve, reject, timer });
      port.postMessage(valid.data);
    });
  }

  private handle(raw: unknown): void {
    const parsed = hostMessageSchema.safeParse(raw);
    if (!parsed.success) return;
    const message = parsed.data;
    if (message.type === "event") {
      if (message.event === "connection") {
        const c = hostEventSchemas.connection.safeParse(message.payload);
        if (c.success) this.setStatus(c.data.connected ? "connected" : "app-offline");
        return;
      }
      this.events.onEvent(message.event, message.payload);
      return;
    }
    const id = message.id;
    if (id === null) return;
    const entry = this.pending.get(id);
    if (!entry) return;
    this.pending.delete(id);
    clearTimeout(entry.timer);
    if (message.type === "result") {
      if (this.status === "app-offline" || this.status === "connecting")
        this.setStatus("connected");
      entry.resolve(message.payload);
    } else {
      if (message.error.code === "APP_NOT_RUNNING") this.setStatus("app-offline");
      entry.reject(new NativeError(message.error.code, message.error.message));
    }
  }

  private handleDisconnect(port: PortLike): void {
    if (this.port !== port) return;
    this.port = null;
    const reason = this.lastError() ?? "";
    const missing = /not found|forbidden|not allowed|exited/i.test(reason);
    this.failAll(
      missing ? "HOST_MISSING" : "DISCONNECTED",
      reason || "Disconnected from RDownloader.",
    );
    this.setStatus(missing ? "host-missing" : "unknown");
  }

  private failAll(code: string, message: string): void {
    for (const entry of this.pending.values()) {
      clearTimeout(entry.timer);
      entry.reject(new NativeError(code, message));
    }
    this.pending.clear();
  }

  private setStatus(status: ConnectionStatus): void {
    if (status === this.status) return;
    this.status = status;
    this.events.onStatus(status);
  }
}
