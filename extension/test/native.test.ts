import { describe, expect, it } from "vitest";
import { HostError, NativeHost, codes, isMissingHost, type PortLike } from "../src/native";

class FakePort implements PortLike {
  sent: any[] = [];
  private msg: Array<(m: any) => void> = [];
  private disc: Array<(p: any) => void> = [];
  onMessage = { addListener: (cb: (m: any) => void) => this.msg.push(cb) };
  onDisconnect = { addListener: (cb: (p: any) => void) => this.disc.push(cb) };
  postMessage(m: unknown) {
    this.sent.push(m);
  }
  disconnect() {}
  reply(m: any) {
    this.msg.forEach((cb) => cb(m));
  }
  close(error?: string) {
    this.disc.forEach((cb) => cb({ error }));
  }
}

describe("native host port", () => {
  it("matches replies to requests by id", async () => {
    const port = new FakePort();
    const host = new NativeHost(() => port, (p) => p.error);
    const a = host.call("status");
    const b = host.call("suggest", { url: "https://github.com/" });
    port.reply({ id: 2, result: [{ title: "GitHub" }] });
    port.reply({ id: 1, result: { locked: false } });
    expect(await a).toEqual({ locked: false });
    expect(await b).toEqual([{ title: "GitHub" }]);
    expect(port.sent[1]).toEqual({ id: 2, method: "suggest", params: { url: "https://github.com/" } });
  });

  it("turns daemon errors into HostError with the code", async () => {
    const port = new FakePort();
    const host = new NativeHost(() => port, (p) => p.error);
    const r = host.call("suggest");
    port.reply({ id: 1, error: { code: codes.LOCKED, message: "cofre travado" } });
    await expect(r).rejects.toMatchObject({ code: codes.LOCKED, message: "cofre travado" });
  });

  it("reports a missing host and reconnects afterwards", async () => {
    let ports = 0;
    const port = new FakePort();
    const host = new NativeHost(() => {
      ports++;
      return port;
    }, (p) => p.error);
    const r = host.call("status");
    port.close("Specified native messaging host not found.");
    const e = (await r.catch((x) => x)) as HostError;
    expect(e.code).toBe("missing");
    host.call("status");
    expect(ports).toBe(2);
  });

  it("recognizes the browsers' missing-host messages", () => {
    expect(isMissingHost("Specified native messaging host not found.")).toBe(true);
    expect(isMissingHost("No such native application dev.omapasswd")).toBe(true);
    expect(isMissingHost("Native host has exited.")).toBe(false);
  });
});
