// Pieces of the passkey flow that don't need a browser: RP ID rules,
// clientDataJSON and base64url.

import { getDomain, getPublicSuffix } from "tldts";

export function b64url(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function fromB64url(text: string): Uint8Array {
  const b = atob(text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4));
  return Uint8Array.from(b, (c) => c.charCodeAt(0));
}

export type RpCheck = { ok: true } | { ok: false; reason: "insecure" | "domain" | "public-suffix" };

/**
 * WebAuthn's rule: the RP ID is the page's host or a registrable suffix of it,
 * never a public suffix (`com.br`, `github.io`), and the page uses HTTPS (or is
 * localhost).
 */
export function checkRpId(rpId: string, pageUrl: string): RpCheck {
  let url: URL;
  try {
    url = new URL(pageUrl);
  } catch {
    return { ok: false, reason: "domain" };
  }
  const host = url.hostname.toLowerCase();
  const local = host === "localhost" || host.endsWith(".localhost");
  if (url.protocol !== "https:" && !(url.protocol === "http:" && local)) return { ok: false, reason: "insecure" };
  const rp = rpId.trim().toLowerCase();
  if (!rp || !(host === rp || host.endsWith(`.${rp}`))) return { ok: false, reason: "domain" };
  if (rp === "localhost") return { ok: true };
  if (getPublicSuffix(rp, { allowPrivateDomains: true }) === rp || !getDomain(rp, { allowPrivateDomains: true })) {
    return { ok: false, reason: "public-suffix" };
  }
  return { ok: true };
}

export interface ClientData {
  type: "webauthn.create" | "webauthn.get";
  challenge: string;
  origin: string;
  crossOrigin: boolean;
  topOrigin?: string;
}

/** clientDataJSON with the frame's real origin, and the top origin for cross-origin iframes. */
export function clientData(kind: "create" | "get", challenge: string, frameUrl: string, topUrl: string): ClientData {
  const origin = new URL(frameUrl).origin;
  const top = new URL(topUrl).origin;
  const data: ClientData = { type: kind === "create" ? "webauthn.create" : "webauthn.get", challenge, origin, crossOrigin: origin !== top };
  if (data.crossOrigin) data.topOrigin = top;
  return data;
}

/** Permissions Policy feature for each call. */
export function policyFeature(kind: "create" | "get"): string {
  return kind === "create" ? "publickey-credentials-create" : "publickey-credentials-get";
}

/** What to do in a frame given its policy answer: proceed, refuse, or let the browser decide. */
export function policyDecision(topFrame: boolean, allows: boolean | undefined): "proceed" | "refuse" | "native" {
  if (topFrame) return "proceed";
  if (allows === undefined) return "native";
  return allows ? "proceed" : "refuse";
}
