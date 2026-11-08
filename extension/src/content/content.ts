// Content script, in every frame. It finds forms, shows the inline menu (an
// extension iframe in the top layer) next to the focused field, fills what the
// background sends after checking that the field and the menu are really
// visible, and reports submitted credentials so the user can save them.
//
// Nothing secret is kept here: values arrive only to be written into fields.

import browser from "webextension-polyfill";
import { fillCard, fillIdentity, fillLogin, fillNewPassword, setValue } from "./fill";
import { type DetectedForm, type Field, type FieldRole, detectForms, formFor, menuKind } from "./forms";
import { checkVisible } from "./visibility";
import { policyDecision, policyFeature } from "../webauthn/rp";

type MenuKind = NonNullable<ReturnType<typeof menuKind>>;

interface OpenMenu {
  sessionId: string;
  field: Field;
  form: DetectedForm;
  role: FieldRole;
  kind: MenuKind;
  host: HTMLElement;
  frame: HTMLIFrameElement;
}

let menu: OpenMenu | null = null;
// Filling moves focus between fields; that must not reopen the menu.
let quietUntil = 0;
let bar: HTMLElement | null = null;
let passkeyPrompt: HTMLElement | null = null;
const MENU_WIDTH = 320;

function hostElement(tag: string): { host: HTMLElement; frame: HTMLIFrameElement } {
  const host = document.createElement(tag);
  host.setAttribute("popover", "manual");
  // The page can still style the host; the visibility checks catch that.
  host.style.cssText =
    "all: initial; position: fixed; margin: 0; padding: 0; border: 0; inset: auto; background: transparent; overflow: visible; z-index: 2147483647;";
  const shadow = host.attachShadow({ mode: "open" });
  const frame = document.createElement("iframe");
  frame.style.cssText =
    "display: block; border: 0; width: 100%; height: 100%; color-scheme: dark; border-radius: 8px; box-shadow: 0 8px 28px rgba(0,0,0,.45); background: #0e0e10;";
  frame.setAttribute("allow", "clipboard-write");
  shadow.appendChild(frame);
  (document.body ?? document.documentElement).appendChild(host);
  return { host, frame };
}

function place(m: OpenMenu, height = 64): void {
  const r = m.field.getBoundingClientRect();
  const width = Math.max(MENU_WIDTH, Math.min(r.width, 420));
  const below = r.bottom + 4 + height <= window.innerHeight;
  const top = below ? r.bottom + 4 : Math.max(4, r.top - 4 - height);
  const left = Math.min(Math.max(4, r.left), Math.max(4, window.innerWidth - width - 4));
  Object.assign(m.host.style, { top: `${top}px`, left: `${left}px`, width: `${width}px`, height: `${height}px` });
}

function closeMenu(): void {
  if (!menu) return;
  const id = menu.sessionId;
  try {
    menu.host.hidePopover();
  } catch {
    /* already closed */
  }
  menu.host.remove();
  menu = null;
  browser.runtime.sendMessage({ type: "menu.closed", sessionId: id }).catch(() => {});
}

async function openMenu(field: Field, form: DetectedForm, role: FieldRole, kind: MenuKind): Promise<OpenMenu | null> {
  if (menu?.field === field) return menu;
  closeMenu();
  // An invisible or covered field never gets the menu.
  if (!checkVisible(field).ok) return null;
  const r = (await browser.runtime.sendMessage({ type: "menu.open", kind })) as { sessionId: string; url: string } | null;
  if (!r || document.activeElement !== field) return null;
  const { host, frame } = hostElement("omapasswd-menu");
  menu = { sessionId: r.sessionId, field, form, role, kind, host, frame };
  place(menu);
  frame.src = r.url;
  host.showPopover();
  return menu;
}

function onFocus(e: FocusEvent): void {
  if (Date.now() < quietUntil) return;
  const el = e.target;
  if (!(el instanceof HTMLInputElement || el instanceof HTMLSelectElement)) return;
  const found = formFor(el);
  if (!found) return;
  const kind = menuKind(found.form, found.role);
  if (!kind) return;
  void openMenu(el, found.form, found.role, kind);
}

function onFocusOut(e: FocusEvent): void {
  if (!menu || e.target !== menu.field) return;
  // Focus moving into the menu iframe is fine; anywhere else closes it.
  setTimeout(() => {
    if (menu && document.activeElement !== menu.field && document.activeElement !== menu.host) closeMenu();
  }, 150);
}

/** Visibility of the field and of the menu right now (background asks before filling). */
function verify(sessionId: string): { ok: boolean; reason?: string } {
  if (!menu || menu.sessionId !== sessionId) return { ok: false, reason: "closed" };
  const field = checkVisible(menu.field);
  if (!field.ok) return { ok: false, reason: `field:${field.reason}` };
  const own = checkVisible(menu.host, { minSize: 24, corners: true });
  if (!own.ok) return { ok: false, reason: `menu:${own.reason}` };
  return { ok: true };
}

function apply(sessionId: string, kind: string, values: Record<string, string>): boolean {
  if (!menu || menu.sessionId !== sessionId) return false;
  // Checked again: the page had the round trip to change things.
  if (!checkVisible(menu.field).ok) return false;
  const { form, field, role } = menu;
  quietUntil = Date.now() + 800;
  switch (kind) {
    case "login":
      fillLogin(form, values);
      break;
    case "new-password":
      fillNewPassword(form, values.password);
      break;
    case "totp":
      setValue(form.fields.otp ?? field, values.code);
      break;
    case "card":
      fillCard(form, values as never);
      break;
    case "identity":
      fillIdentity(form, values);
      break;
    default:
      return false;
  }
  void role;
  closeMenu();
  return true;
}

// Submitted credentials, so the background can offer to save or update.
let lastReport = "";

function report(form: DetectedForm): void {
  const value = (el?: Field) => (el && "value" in el ? el.value : "");
  const username = value(form.fields.username) || value(form.fields.email);
  const current = value(form.fields["current-password"]);
  const next = value(form.fields["new-password"]);
  if (!current && !next) return;
  const key = `${form.kind}|${username}|${current}|${next}`;
  if (key === lastReport) return;
  lastReport = key;
  browser.runtime
    .sendMessage({ type: "submitted", kind: form.kind, username, password: current, newPassword: next })
    .catch(() => {});
}

function formOf(target: EventTarget | null): DetectedForm | undefined {
  if (!(target instanceof Element)) return undefined;
  const forms = detectForms(document).filter((f) => f.passwords.length > 0);
  return forms.find((f) => f.root.contains(target) || target.contains(f.root));
}

document.addEventListener("submit", (e) => {
  const f = formOf(e.target);
  if (f) report(f);
}, true);
document.addEventListener("click", (e) => {
  const button = (e.target as Element | null)?.closest?.("button, input[type=submit], [role=button]");
  if (!button) return;
  const f = formOf(button);
  if (f && (button.matches("[type=submit], button:not([type])") || /entrar|sign|log|criar|salvar|save|alterar|change|continu/i.test(button.textContent ?? ""))) {
    report(f);
  }
}, true);
document.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
    const f = formOf(e.target);
    if (f) report(f);
  }
  if (e.key === "Escape") closeMenu();
}, true);

// Save/update bar, only in the top frame.
function showBar(offerId: string): void {
  if (window !== window.top) return;
  bar?.remove();
  const { host, frame } = hostElement("omapasswd-bar");
  Object.assign(host.style, { top: "12px", right: "12px", left: "auto", width: "360px", height: "196px" });
  frame.src = browser.runtime.getURL(`save.html#${offerId}`);
  host.showPopover();
  bar = host;
}

// Passkey prompt, only in the top frame (the request may come from an iframe).
function showPasskeyPrompt(promptId: string): void {
  if (window !== window.top) return;
  passkeyPrompt?.remove();
  const { host, frame } = hostElement("omapasswd-passkey");
  const width = Math.min(400, window.innerWidth - 24);
  Object.assign(host.style, { top: "16px", left: `${Math.max(12, (window.innerWidth - width) / 2)}px`, width: `${width}px`, height: "250px" });
  frame.src = browser.runtime.getURL(`passkey.html#${promptId}`);
  host.showPopover();
  passkeyPrompt = host;
}

// Requests from the page's world (src/webauthn/shim.ts).
window.addEventListener("message", (e) => {
  if (e.source !== window || e.data?.type !== "omapasswd-webauthn-request") return;
  const { id, kind, options, mediation, abort } = e.data;
  const target = location.origin === "null" ? "*" : location.origin;
  const reply = (r: Record<string, unknown>) => window.postMessage({ type: "omapasswd-webauthn-response", id, ...r }, target);
  if (abort) {
    browser.runtime.sendMessage({ type: "webauthn.abort", id }).catch(() => {});
    return;
  }
  // In an iframe the page must have granted publickey-credentials-get/create.
  const policy = (document as any).featurePolicy ?? (document as any).permissionsPolicy;
  let allows: boolean | undefined = policy?.allowsFeature ? policy.allowsFeature(policyFeature(kind)) : undefined;
  if (allows === undefined && window !== window.top) {
    try {
      // Same-origin frames are allowed by default.
      if (window.top!.location.origin === location.origin) allows = true;
    } catch {
      /* cross-origin: let the browser enforce its own policy */
    }
  }
  const decision = policyDecision(window === window.top, allows);
  if (decision === "refuse") {
    reply({ error: { name: "NotAllowedError", message: "The page has not allowed passkeys in this frame." } });
    return;
  }
  if (decision === "native") {
    reply({ fallback: true });
    return;
  }
  browser.runtime
    .sendMessage({ type: "webauthn", id, kind, options, mediation })
    .then((r: any) => reply(r ?? { fallback: true }))
    .catch(() => reply({ fallback: true }));
});

browser.runtime.onMessage.addListener((msg: any): any => {
  switch (msg?.type) {
    case "passkey.prompt":
      showPasskeyPrompt(msg.promptId);
      return;
    case "passkey.prompt.close":
      passkeyPrompt?.remove();
      passkeyPrompt = null;
      return;
    case "passkey.prompt.verify":
      if (!passkeyPrompt) return Promise.resolve({ ok: false, reason: "closed" });
      return Promise.resolve(checkVisible(passkeyPrompt, { minSize: 24, corners: true }));
    case "verify":
      return Promise.resolve(verify(msg.sessionId));
    case "apply":
      return Promise.resolve(apply(msg.sessionId, msg.kind, msg.values));
    case "menu.resize":
      if (menu && menu.sessionId === msg.sessionId) place(menu, Math.min(320, Math.max(40, msg.height)));
      return;
    case "menu.close":
      if (menu?.sessionId === msg.sessionId) closeMenu();
      return;
    case "offer.show":
      showBar(msg.offerId);
      return;
    case "offer.close":
      bar?.remove();
      bar = null;
      return;
    case "shortcut":
      // Every frame gets the command; only the focused one answers.
      if (!document.hasFocus()) return;
      return shortcut();
  }
});

/** Ctrl+Shift+L: fill the login of this page, or open the menu to choose. */
async function shortcut(): Promise<boolean> {
  if (!document.hasFocus()) return false;
  const login = detectForms(document).find((f) => f.kind === "login");
  if (!login) return false;
  const active = document.activeElement;
  const field =
    (Object.values(login.fields).find((f) => f === active) as Field | undefined) ??
    login.fields.username ??
    login.fields["current-password"];
  if (!field) return false;
  field.focus();
  const role: FieldRole = field === login.fields.username ? "username" : "current-password";
  const m = await openMenu(field, login, role, "login");
  if (!m) return false;
  const r = (await browser.runtime.sendMessage({ type: "shortcut.fill", sessionId: m.sessionId })) as { filled?: boolean };
  return r?.filled === true;
}

document.addEventListener("focusin", onFocus, true);
document.addEventListener("focusout", onFocusOut, true);
window.addEventListener("resize", () => menu && place(menu, menu.host.offsetHeight), { passive: true });
window.addEventListener("scroll", () => menu && place(menu, menu.host.offsetHeight), { passive: true, capture: true });

// A form sent just before this page loaded may still be waiting for an answer.
if (window === window.top) {
  browser.runtime
    .sendMessage({ type: "offer.pending" })
    .then((r: any) => r?.offerId && showBar(r.offerId))
    .catch(() => {});
}
// Already focused when the script arrived (autofocus fields).
if (document.activeElement instanceof HTMLInputElement) onFocus({ target: document.activeElement } as unknown as FocusEvent);
