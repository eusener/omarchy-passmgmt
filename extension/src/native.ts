// The native messaging port to `omapasswd native-host`. One port for the
// whole background: it keeps the Chromium service worker alive, and each
// request carries an id the host echoes back.

export const NATIVE_HOST = "dev.omapasswd";

/** JSON-RPC codes from the daemon that the extension handles. */
export const codes = {
  NOT_ALLOWED: -32001,
  LOCKED: -32002,
  DENIED: -32004,
  NOT_FOUND: -32006,
  UNAVAILABLE: -32008,
} as const;

export interface PortLike {
  postMessage(message: unknown): void;
  onMessage: { addListener(cb: (message: any) => void): void };
  onDisconnect: { addListener(cb: (port: any) => void): void };
  disconnect(): void;
}

/** Why a request failed. `missing` means the browser can't start the host at all. */
export class HostError extends Error {
  constructor(
    readonly code: number | "missing",
    message: string,
  ) {
    super(message);
  }
}

/** The browser couldn't find or start the host (not installed, or a Flatpak/Snap browser). */
export function isMissingHost(message: string): boolean {
  return /not found|no such native application|access to the specified native messaging host is forbidden|failed to start/i.test(
    message,
  );
}

type Pending = { resolve: (v: any) => void; reject: (e: HostError) => void; timer?: ReturnType<typeof setTimeout> };

export class NativeHost {
  private port: PortLike | null = null;
  private pending = new Map<number, Pending>();
  private next = 1;
  /** Last reason the port closed, for the popup. */
  lastError = "";

  constructor(
    private readonly connect: () => PortLike,
    private readonly lastRuntimeError: (port: any) => string | undefined,
  ) {}

  private ensure(): PortLike {
    if (this.port) return this.port;
    const port = this.connect();
    port.onMessage.addListener((m) => this.onMessage(m));
    port.onDisconnect.addListener((p) => {
      const reason = this.lastRuntimeError(p) ?? "Native host has exited.";
      this.lastError = reason;
      this.port = null;
      const code = isMissingHost(reason) ? "missing" : codes.UNAVAILABLE;
      for (const [, p2] of this.pending) {
        if (p2.timer) clearTimeout(p2.timer);
        p2.reject(new HostError(code, reason));
      }
      this.pending.clear();
    });
    this.port = port;
    return port;
  }

  private onMessage(m: { id?: number; result?: unknown; error?: { code: number; message: string } }): void {
    if (typeof m?.id !== "number") return;
    const p = this.pending.get(m.id);
    if (!p) return;
    this.pending.delete(m.id);
    if (p.timer) clearTimeout(p.timer);
    if (m.error) p.reject(new HostError(m.error.code, m.error.message));
    else p.resolve(m.result ?? null);
  }

  /** Calls a daemon method. `timeoutMs` 0 waits forever (unlock prompts wait for the user). */
  call<T = any>(method: string, params: unknown = null, timeoutMs = 20_000): Promise<T> {
    let port: PortLike;
    try {
      port = this.ensure();
    } catch (e) {
      return Promise.reject(new HostError("missing", String(e)));
    }
    const id = this.next++;
    return new Promise<T>((resolve, reject) => {
      const p: Pending = { resolve, reject };
      if (timeoutMs > 0) {
        p.timer = setTimeout(() => {
          this.pending.delete(id);
          reject(new HostError(codes.UNAVAILABLE, "o omapasswd não respondeu"));
        }, timeoutMs);
      }
      this.pending.set(id, p);
      try {
        port.postMessage({ id, method, params });
      } catch (e) {
        this.pending.delete(id);
        reject(new HostError("missing", String(e)));
      }
    });
  }
}
