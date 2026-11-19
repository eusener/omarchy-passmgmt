// Background of the omapasswd extension. A service worker on Chromium and an
// event page on Firefox; the build picks the manifest form, the code is the same.
//
// It owns the native port and decides what each frame may get. The URL sent
// to the daemon always comes from the browser (`sender.url`), never from the
// page. Before filling, it makes the frame confirm that the field and the
// menu are visible, with `pointer-events` forced on by a user stylesheet so an
// overlay can't hide from that check. Cards and 2FA codes also need a click in
// an extension window the page can't reach.

import browser, { type Runtime } from "webextension-polyfill";
import { HostError, NATIVE_HOST, NativeHost, codes } from "./native";
import { b64url, checkRpId, clientData } from "./webauthn/rp";

export { NATIVE_HOST };

const host = new NativeHost(
  () => browser.runtime.connectNative(NATIVE_HOST) as never,
  (port) =>
    (globalThis as any).chrome?.runtime?.lastError?.message ?? port?.error?.message ?? undefined,
);

type Kind = "login" | "new-password" | "totp" | "card" | "identity";

interface Session {
  tabId: number;
  frameId: number;
  url: string;
  topUrl: string;
  kind: Kind;
  /** Last item list shown, for the confirmation text. */
  items: Array<Record<string, any>>;
}

interface Offer {
  tabId: number;
  url: string;
  username: string;
  password: string;
  status: "new" | "changed";
  item?: { vault_id: string; item_id: string; title: string; username: string; writable: boolean };
  createdAt: number;
  shown: boolean;
}

const sessions = new Map<string, Session>();
const offers = new Map<string, Offer>();
const confirmations = new Map<string, { info: Record<string, string>; resolve: (ok: boolean) => void; windowId?: number }>();
const OFFER_TTL = 3 * 60_000;

/** Daemon codes for passkeys (see omapasswd_proto::ipc::codes). */
const UV_REQUIRED = -32013;
const PASSKEY_EXISTS = -32014;

type WebauthnReply = { credential?: unknown; fallback?: true; error?: { name: string; message: string } };

interface PasskeyRequest {
  id: string;
  tabId: number;
  frameId: number;
  kind: "create" | "get";
  url: string;
  rpId: string;
  clientDataJSON: string;
  clientDataHash: string;
  options: any;
  uvRequired: boolean;
  conditional: boolean;
  promptId?: string;
  resolve: (r: WebauthnReply) => void;
}

const passkeyRequests = new Map<string, PasskeyRequest>();
const prompts = new Map<string, string>();

function id(): string {
  return crypto.randomUUID();
}

function hostname(url: string): string {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
}

/** What the popup and the menu need to know about the connection. */
async function status(): Promise<{ state: "ok" | "locked" | "missing" | "unavailable"; message?: string }> {
  try {
    const s = await host.call<{ locked: boolean }>("status", null, 5000);
    return { state: s.locked ? "locked" : "ok" };
  } catch (e) {
    return errorState(e);
  }
}

function errorState(e: unknown): { state: "locked" | "missing" | "unavailable"; message?: string } {
  if (e instanceof HostError) {
    if (e.code === "missing") return { state: "missing", message: e.message };
    if (e.code === codes.LOCKED) return { state: "locked" };
    return { state: "unavailable", message: e.message };
  }
  return { state: "unavailable", message: String(e) };
}

async function drafts(): Promise<Record<string, { password: string; at: number }>> {
  const r = await browser.storage.session.get("drafts").catch(() => ({}) as Record<string, any>);
  return (r as any).drafts ?? {};
}

async function never(): Promise<string[]> {
  const r = await browser.storage.local.get("never");
  return (r.never as string[]) ?? [];
}

/** The frame checks the field and the menu, with every element hit-testable. */
async function verify(s: Session, sessionId: string, type = "verify"): Promise<{ ok: boolean; reason?: string }> {
  const css = "*, *::before, *::after { pointer-events: auto !important; }";
  const target = { tabId: s.tabId, frameIds: [s.frameId] };
  let inserted = false;
  try {
    await browser.scripting.insertCSS({ target, css, origin: "USER" });
    inserted = true;
  } catch {
    /* without the stylesheet the check is weaker, not skipped */
  }
  try {
    return (await browser.tabs.sendMessage(s.tabId, { type, sessionId }, { frameId: s.frameId })) as never;
  } catch {
    return { ok: false, reason: "frame" };
  } finally {
    if (inserted) await browser.scripting.removeCSS({ target, css, origin: "USER" }).catch(() => {});
  }
}

/** A window of the extension, out of the page's reach, to confirm a card or a 2FA code. */
async function confirmInWindow(info: Record<string, string>): Promise<boolean> {
  const cid = id();
  return new Promise<boolean>((resolve) => {
    confirmations.set(cid, { info, resolve });
    browser.windows
      .create({ url: browser.runtime.getURL(`confirm.html#${cid}`), type: "popup", width: 400, height: 260, focused: true })
      .then((w) => {
        const c = confirmations.get(cid);
        if (c) c.windowId = w.id;
      })
      .catch(() => {
        confirmations.delete(cid);
        resolve(false);
      });
  });
}

browser.windows?.onRemoved.addListener((windowId) => {
  for (const [cid, c] of confirmations) {
    if (c.windowId === windowId) {
      confirmations.delete(cid);
      c.resolve(false);
    }
  }
});

async function choose(sessionId: string, vaultId: string, itemId: string): Promise<{ ok: boolean; reason?: string }> {
  const s = sessions.get(sessionId);
  if (!s) return { ok: false, reason: "closed" };
  const v = await verify(s, sessionId);
  if (!v.ok) return v;
  if (s.kind === "card" || s.kind === "totp") {
    const item = s.items.find((i) => i.id === itemId) ?? {};
    const ok = await confirmInWindow({
      kind: s.kind,
      title: String(item.title ?? ""),
      detail: s.kind === "card" ? `•••• ${item.last4 ?? ""}` : String(item.username ?? ""),
      site: hostname(s.url),
    });
    if (!ok) return { ok: false, reason: "cancelled" };
  }
  const r = await host.call<{ values: Record<string, string> }>("fill", {
    url: s.url,
    vault_id: vaultId,
    item_id: itemId,
    kind: s.kind === "new-password" ? "login" : s.kind,
  });
  const done = await browser.tabs
    .sendMessage(s.tabId, { type: "apply", sessionId, kind: s.kind, values: r.values }, { frameId: s.frameId })
    .catch(() => false);
  return done ? { ok: true } : { ok: false, reason: "field" };
}

async function generate(sessionId: string, reuse: boolean): Promise<{ ok: boolean; reason?: string }> {
  const s = sessions.get(sessionId);
  if (!s) return { ok: false, reason: "closed" };
  const v = await verify(s, sessionId);
  if (!v.ok) return v;
  const site = hostname(s.url);
  const all = await drafts();
  let password = reuse ? all[site]?.password : undefined;
  if (!password) {
    password = await host.call<string>("generate", { kind: "password", length: 20, symbols: true });
    // Draft in memory only (storage.session) until the form is sent.
    all[site] = { password, at: Date.now() };
    await browser.storage.session.set({ drafts: all }).catch(() => {});
  }
  const done = await browser.tabs
    .sendMessage(s.tabId, { type: "apply", sessionId, kind: "new-password", values: { password } }, { frameId: s.frameId })
    .catch(() => false);
  return done ? { ok: true } : { ok: false, reason: "field" };
}

async function submitted(sender: Runtime.MessageSender, msg: any): Promise<void> {
  const url = sender.url ?? "";
  const tabId = sender.tab?.id;
  if (tabId === undefined || !url.startsWith("http")) return;
  const site = hostname(url);
  const password: string = msg.newPassword || msg.password;
  if (!password) return;
  let check: any;
  try {
    check = await host.call("check_login", { url, username: msg.username ?? "", password });
  } catch {
    return;
  }
  if (check.status === "same") return;
  if (check.status === "new" && (await never()).includes(site)) return;
  if (check.status === "changed" && !check.writable) return;
  // The draft served its purpose once the form went out.
  const all = await drafts();
  if (all[site]) {
    delete all[site];
    await browser.storage.session.set({ drafts: all }).catch(() => {});
  }
  const offerId = id();
  offers.set(offerId, {
    tabId,
    url,
    username: msg.username ?? "",
    password,
    status: check.status,
    item: check.status === "changed" ? check : undefined,
    createdAt: Date.now(),
    shown: false,
  });
  setTimeout(() => offers.delete(offerId), OFFER_TTL);
  try {
    await browser.tabs.sendMessage(tabId, { type: "offer.show", offerId }, { frameId: 0 });
    offers.get(offerId)!.shown = true;
  } catch {
    /* the page is navigating: the next page asks for it */
  }
}

async function answerOffer(offerId: string, action: string, title?: string, vaultId?: string): Promise<{ ok: boolean; error?: string }> {
  const o = offers.get(offerId);
  if (!o) return { ok: false, error: "expired" };
  try {
    if (action === "save") {
      await host.call("save_login", { url: o.url, username: o.username, password: o.password, title, vault_id: vaultId });
    } else if (action === "update" && o.item) {
      await host.call("update_login", { url: o.url, vault_id: o.item.vault_id, item_id: o.item.item_id, password: o.password });
    } else if (action === "never") {
      const list = await never();
      const site = hostname(o.url);
      if (!list.includes(site)) await browser.storage.local.set({ never: [...list, site] });
    }
  } catch (e) {
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
  offers.delete(offerId);
  await browser.tabs.sendMessage(o.tabId, { type: "offer.close" }, { frameId: 0 }).catch(() => {});
  return { ok: true };
}

const notAllowed = (message = "The operation was cancelled.") => ({ error: { name: "NotAllowedError", message } });

function finish(req: PasskeyRequest, reply: WebauthnReply): void {
  if (!passkeyRequests.has(req.id)) return;
  passkeyRequests.delete(req.id);
  if (req.promptId) {
    prompts.delete(req.promptId);
    void browser.tabs.sendMessage(req.tabId, { type: "passkey.prompt.close" }, { frameId: 0 }).catch(() => {});
  }
  req.resolve(reply);
}

/** Calls the daemon; when the site requires UV and the last full unlock is old, re-verifies once. */
async function withUv<T>(call: () => Promise<T>): Promise<T> {
  try {
    return await call();
  } catch (e) {
    if (!(e instanceof HostError) || e.code !== UV_REQUIRED) throw e;
    await host.call("reverify", null, 0);
    return call();
  }
}

function credentialJson(req: PasskeyRequest, r: any): unknown {
  if (req.kind === "create") {
    return {
      id: r.credential_id,
      rawId: r.credential_id,
      type: "public-key",
      authenticatorAttachment: "platform",
      response: {
        clientDataJSON: req.clientDataJSON,
        attestationObject: r.attestation_object,
        authenticatorData: r.auth_data,
        publicKey: r.public_key,
        publicKeyAlgorithm: r.algorithm,
        transports: ["internal", "hybrid"],
      },
      clientExtensionResults: { credProps: { rk: true } },
    };
  }
  return {
    id: r.credential_id,
    rawId: r.credential_id,
    type: "public-key",
    authenticatorAttachment: "platform",
    response: {
      clientDataJSON: req.clientDataJSON,
      authenticatorData: r.auth_data,
      signature: r.signature,
      userHandle: r.user_handle,
    },
    clientExtensionResults: {},
  };
}

async function sign(req: PasskeyRequest, vaultId: string, itemId: string): Promise<void> {
  const r = await withUv(() =>
    host.call("passkey.get", {
      url: req.url,
      rp_id: req.rpId,
      vault_id: vaultId,
      item_id: itemId,
      client_data_hash: req.clientDataHash,
      uv_required: req.uvRequired,
    }),
  );
  finish(req, { credential: credentialJson(req, r) });
}

async function webauthn(sender: Runtime.MessageSender, msg: any): Promise<WebauthnReply> {
  const tabId = sender.tab?.id;
  const url = sender.url ?? "";
  if (tabId === undefined || !url) return { fallback: true };
  const kind: "create" | "get" = msg.kind;
  const o = msg.options;
  const rpId: string = (kind === "create" ? o.rp?.id : o.rpId) || new URL(url).hostname;
  const rp = checkRpId(rpId, url);
  if (!rp.ok) return { error: { name: "SecurityError", message: `The RP ID "${rpId}" is not valid for this page.` } };
  if (kind === "create" && !(o.pubKeyCredParams ?? []).some((p: any) => p.alg === -7 || p.alg === -8)) return { fallback: true };
  const data = JSON.stringify(clientData(kind, o.challenge, url, sender.tab?.url ?? url));
  const bytes = new TextEncoder().encode(data);
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  const uvRequired =
    kind === "create" ? o.authenticatorSelection?.userVerification === "required" : o.userVerification === "required";
  const conditional = kind === "get" && msg.mediation === "conditional";
  const st = await status();
  if (st.state === "missing" || st.state === "unavailable") return { fallback: true };
  let list: any[] = [];
  if (kind === "get" && st.state === "ok") {
    list = await host
      .call<any[]>("passkey.list", { url, rp_id: rpId, allow: (o.allowCredentials ?? []).map((c: any) => c.id) })
      .catch(() => []);
    // Nothing of ours for this site: the browser handles it as usual.
    if (list.length === 0) return { fallback: true };
  }
  if (conditional && st.state !== "ok") return { fallback: true };
  return new Promise<WebauthnReply>((resolve) => {
    const req: PasskeyRequest = {
      id: msg.id,
      tabId,
      frameId: sender.frameId ?? 0,
      kind,
      url,
      rpId,
      clientDataJSON: b64url(bytes),
      clientDataHash: b64url(hash),
      options: o,
      uvRequired,
      conditional,
      resolve,
    };
    passkeyRequests.set(req.id, req);
    // Conditional requests wait for a choice in the inline menu of the username field.
    if (conditional) return;
    req.promptId = id();
    prompts.set(req.promptId, req.id);
    browser.tabs.sendMessage(tabId, { type: "passkey.prompt", promptId: req.promptId }, { frameId: 0 }).catch(() => finish(req, { fallback: true }));
  });
}

async function promptAnswer(msg: any): Promise<{ ok: boolean; error?: string }> {
  const req = passkeyRequests.get(prompts.get(msg.promptId) ?? "");
  if (!req) return { ok: false };
  if (msg.action === "cancel") {
    finish(req, notAllowed());
    return { ok: true };
  }
  if (msg.action === "other") {
    finish(req, { fallback: true });
    return { ok: true };
  }
  if (msg.action === "unlock") {
    await host.call("unlock.prompt", null, 0).catch(() => {});
    return { ok: true };
  }
  // The prompt must really be visible, with pointer-events forced on, before anything is signed.
  const v = await verify({ tabId: req.tabId, frameId: 0 } as Session, "", "passkey.prompt.verify");
  if (!v.ok) return { ok: false };
  try {
    if (msg.action === "save") {
      const r = await withUv(() =>
        host.call("passkey.create", {
          url: req.url,
          rp_id: req.rpId,
          user: { id: req.options.user.id, name: req.options.user.name ?? "", display_name: req.options.user.displayName ?? "" },
          algorithms: (req.options.pubKeyCredParams ?? []).map((p: any) => p.alg),
          client_data_hash: req.clientDataHash,
          uv_required: req.uvRequired,
          exclude: (req.options.excludeCredentials ?? []).map((c: any) => c.id),
          vault_id: msg.vaultId,
        }),
      );
      finish(req, { credential: credentialJson(req, r) });
    } else if (msg.action === "use") {
      await sign(req, msg.vaultId, msg.itemId);
    }
    return { ok: true };
  } catch (e) {
    if (e instanceof HostError && e.code === PASSKEY_EXISTS) {
      finish(req, { error: { name: "InvalidStateError", message: e.message } });
      return { ok: true };
    }
    if (e instanceof HostError && (e.code === codes.DENIED || e.code === UV_REQUIRED)) {
      finish(req, notAllowed(e.message));
      return { ok: true };
    }
    return { ok: false, error: e instanceof Error ? e.message : String(e) };
  }
}

/** A conditional passkey request waiting in this frame, if any. */
function conditionalFor(s: Session): PasskeyRequest | undefined {
  for (const r of passkeyRequests.values()) if (r.conditional && r.tabId === s.tabId && r.frameId === s.frameId) return r;
  return undefined;
}

async function activeTab() {
  const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
  return tab;
}

async function handle(msg: any, sender: Runtime.MessageSender): Promise<unknown> {
  switch (msg?.type) {
    case "status":
      return status();
    case "menu.open": {
      if (sender.tab?.id === undefined || !sender.url) return null;
      const sessionId = id();
      sessions.set(sessionId, {
        tabId: sender.tab.id,
        frameId: sender.frameId ?? 0,
        url: sender.url,
        topUrl: sender.tab.url ?? sender.url,
        kind: msg.kind,
        items: [],
      });
      return { sessionId, url: browser.runtime.getURL(`menu.html#${sessionId}`) };
    }
    case "menu.closed":
      sessions.delete(msg.sessionId);
      return null;
    case "menu.items": {
      const s = sessions.get(msg.sessionId);
      if (!s) return { error: "closed" };
      try {
        if (s.kind === "new-password") {
          const d = (await drafts())[hostname(s.url)];
          return { kind: s.kind, items: [], draft: Boolean(d) };
        }
        const items = await host.call<Array<Record<string, any>>>("suggest", { url: s.url, top_url: s.topUrl, kind: s.kind });
        s.items = items;
        // A site waiting for a conditional passkey request gets its passkeys in the menu.
        const cond = s.kind === "login" ? conditionalFor(s) : undefined;
        const passkeys = cond
          ? await host
              .call<any[]>("passkey.list", { url: cond.url, rp_id: cond.rpId, allow: (cond.options.allowCredentials ?? []).map((c: any) => c.id) })
              .catch(() => [])
          : [];
        return { kind: s.kind, items, passkeys, site: hostname(s.url) };
      } catch (e) {
        return { kind: s.kind, items: [], ...errorState(e) };
      }
    }
    case "menu.choose":
      return choose(msg.sessionId, msg.vaultId, msg.itemId).catch((e) => ({ ok: false, reason: String(e?.message ?? e) }));
    case "menu.passkey": {
      const s = sessions.get(msg.sessionId);
      const req = s && conditionalFor(s);
      if (!s || !req) return { ok: false, reason: "closed" };
      const v = await verify(s, msg.sessionId);
      if (!v.ok) return v;
      try {
        await sign(req, msg.vaultId, msg.itemId);
      } catch (e) {
        return { ok: false, reason: e instanceof Error ? e.message : String(e) };
      }
      await browser.tabs.sendMessage(s.tabId, { type: "menu.close", sessionId: msg.sessionId }, { frameId: s.frameId }).catch(() => {});
      return { ok: true };
    }
    case "webauthn":
      return webauthn(sender, msg);
    case "webauthn.abort": {
      const req = passkeyRequests.get(msg.id);
      if (req && req.tabId === sender.tab?.id) finish(req, { error: { name: "AbortError", message: "The operation was aborted." } });
      return null;
    }
    case "passkey.prompt.get": {
      const req = passkeyRequests.get(prompts.get(msg.promptId) ?? "");
      if (!req) return null;
      const st = await status();
      const base = { kind: req.kind, rp: req.rpId, user: req.options.user?.name ?? "", locked: st.state === "locked" };
      if (base.locked) return base;
      if (req.kind === "create") return { ...base, targets: await host.call("save_targets").catch(() => []) };
      const list = await host
        .call("passkey.list", { url: req.url, rp_id: req.rpId, allow: (req.options.allowCredentials ?? []).map((c: any) => c.id) })
        .catch(() => []);
      return { ...base, list };
    }
    case "passkey.prompt.answer":
      return promptAnswer(msg);
    case "menu.generate":
      return generate(msg.sessionId, msg.reuse === true).catch((e) => ({ ok: false, reason: String(e?.message ?? e) }));
    case "menu.resize":
    case "menu.close": {
      const s = sessions.get(msg.sessionId);
      if (s) await browser.tabs.sendMessage(s.tabId, msg, { frameId: s.frameId }).catch(() => {});
      return null;
    }
    case "shortcut.fill": {
      const s = sessions.get(msg.sessionId);
      if (!s) return { filled: false };
      const items = await host.call<Array<Record<string, any>>>("suggest", { url: s.url, top_url: s.topUrl, kind: "login" }).catch(() => []);
      s.items = items;
      if (items.length !== 1) return { filled: false, count: items.length };
      // A single login: the menu stays up for the visibility check, then closes on fill.
      await new Promise((r) => setTimeout(r, 350));
      const r = await choose(msg.sessionId, items[0].vault_id, items[0].id).catch(() => ({ ok: false }));
      return { filled: r.ok };
    }
    case "unlock":
      try {
        await host.call("unlock.prompt", null, 0);
      } catch {
        /* status below says what happened */
      }
      return status();
    case "lock":
      await host.call("lock").catch(() => {});
      return status();
    case "submitted":
      await submitted(sender, msg);
      return null;
    case "offer.pending": {
      const tabId = sender.tab?.id;
      for (const [offerId, o] of offers) {
        if (o.tabId === tabId && !o.shown && Date.now() - o.createdAt < OFFER_TTL) {
          o.shown = true;
          return { offerId };
        }
      }
      return null;
    }
    case "offer.get": {
      const o = offers.get(msg.offerId);
      if (!o) return null;
      const targets = o.status === "new" ? await host.call("save_targets").catch(() => []) : [];
      return { status: o.status, username: o.username, site: hostname(o.url), item: o.item, targets };
    }
    case "offer.answer":
      return answerOffer(msg.offerId, msg.action, msg.title, msg.vaultId);
    case "confirm.get":
      return confirmations.get(msg.id)?.info ?? null;
    case "confirm.answer": {
      const c = confirmations.get(msg.id);
      if (!c) return null;
      confirmations.delete(msg.id);
      c.resolve(msg.ok === true);
      if (c.windowId !== undefined) await browser.windows.remove(c.windowId).catch(() => {});
      return null;
    }
    case "popup.suggest": {
      const tab = await activeTab();
      if (!tab?.url?.startsWith("http")) return { items: [], site: "" };
      try {
        // As passkeys do site aparecem também, só para mostrar: quem as usa é o
        // próprio site, pelo WebAuthn. Um daemon antigo não conhece o tipo.
        const [logins, passkeys] = await Promise.all([
          host.call<any[]>("suggest", { url: tab.url }),
          host.call<any[]>("suggest", { url: tab.url, kind: "passkey" }).catch(() => []),
        ]);
        return { items: [...logins, ...passkeys], site: hostname(tab.url) };
      } catch (e) {
        return { items: [], site: hostname(tab.url), ...errorState(e) };
      }
    }
    case "popup.value": {
      const tab = await activeTab();
      if (!tab?.url) return null;
      const r = await host.call<{ values: Record<string, string> }>("fill", { url: tab.url, vault_id: msg.vaultId, item_id: msg.itemId });
      return r.values[msg.field] ?? null;
    }
  }
  return undefined;
}

browser.runtime.onMessage.addListener((msg: any, sender: Runtime.MessageSender): any => {
  // Only the extension's own pages and content scripts talk to the background.
  if (sender.id !== browser.runtime.id) return;
  const r = handle(msg, sender);
  return r;
});

browser.commands?.onCommand.addListener(async (command) => {
  if (command !== "fill-login") return;
  const tab = await activeTab();
  if (tab?.id !== undefined) await browser.tabs.sendMessage(tab.id, { type: "shortcut" }).catch(() => {});
});

// Connecting now keeps the Chromium service worker alive while the browser runs.
void host.call("status", null, 5000).catch(() => {});
