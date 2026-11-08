import { describe, expect, it } from "vitest";
import { b64url, checkRpId, clientData, fromB64url, policyDecision } from "../src/webauthn/rp";

describe("RP ID", () => {
  it("accepts the host and its registrable suffixes", () => {
    expect(checkRpId("exemplo.com", "https://exemplo.com/login")).toEqual({ ok: true });
    expect(checkRpId("exemplo.com", "https://app.exemplo.com/")).toEqual({ ok: true });
    expect(checkRpId("app.exemplo.com.br", "https://app.exemplo.com.br/")).toEqual({ ok: true });
    expect(checkRpId("localhost", "http://localhost:3000/")).toEqual({ ok: true });
  });

  it("refuses another domain", () => {
    expect(checkRpId("exemplo.com", "https://evil.example/")).toEqual({ ok: false, reason: "domain" });
    expect(checkRpId("exemplo.com", "https://exemplo.com.evil.example/")).toEqual({ ok: false, reason: "domain" });
    expect(checkRpId("exemplo.com", "https://notexemplo.com/")).toEqual({ ok: false, reason: "domain" });
  });

  it("refuses public suffixes, including private ones", () => {
    expect(checkRpId("com.br", "https://app.exemplo.com.br/")).toEqual({ ok: false, reason: "public-suffix" });
    expect(checkRpId("github.io", "https://ana.github.io/")).toEqual({ ok: false, reason: "public-suffix" });
  });

  it("refuses pages without HTTPS", () => {
    expect(checkRpId("exemplo.com", "http://exemplo.com/")).toEqual({ ok: false, reason: "insecure" });
  });
});

describe("clientDataJSON", () => {
  it("uses the frame's origin and adds topOrigin in cross-origin iframes", () => {
    expect(clientData("get", "abc", "https://exemplo.com/login", "https://exemplo.com/")).toEqual({
      type: "webauthn.get", challenge: "abc", origin: "https://exemplo.com", crossOrigin: false,
    });
    expect(clientData("create", "abc", "https://auth.provedor.example/frame", "https://loja.example/checkout")).toEqual({
      type: "webauthn.create", challenge: "abc", origin: "https://auth.provedor.example", crossOrigin: true,
      topOrigin: "https://loja.example",
    });
  });

  it("round-trips base64url", () => {
    const bytes = new Uint8Array([0, 255, 62, 63, 1, 2, 3]);
    expect(fromB64url(b64url(bytes))).toEqual(bytes);
    expect(b64url(bytes)).not.toMatch(/[+/=]/);
  });
});

describe("Permissions Policy in iframes", () => {
  it("refuses an iframe the page didn't allow, and leaves unknown cases to the browser", () => {
    expect(policyDecision(true, undefined)).toBe("proceed");
    expect(policyDecision(false, false)).toBe("refuse");
    expect(policyDecision(false, true)).toBe("proceed");
    expect(policyDecision(false, undefined)).toBe("native");
  });
});
