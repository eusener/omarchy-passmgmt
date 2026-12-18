// The extension in Chromium against a fake native host: filling, the
// clickjacking defenses, the confirmation window, saving and updating.
import { type BrowserContext, type Page, type Worker, expect, test } from "@playwright/test";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { CHROMIUM_ID } from "../src/manifest";

const __dirname = dirname(fileURLToPath(import.meta.url));

const EXT = resolve(__dirname, "../dist/chromium");
const CHROMIUM = process.env.CHROMIUM ?? "/usr/bin/chromium";
const EXT_ID = CHROMIUM_ID;

interface Env {
  context: BrowserContext;
  worker: Worker;
  dir: string;
  profile: string;
}

const ITEMS = [
  { id: "gh", type: "login", site: "github.example", title: "GitHub", username: "ana", totp: true,
    values: { username: "ana", password: "senha-velha" } },
  { id: "visa", type: "card", title: "Visa", brand: "Visa", last4: "1234",
    values: { holder: "ANA SOUZA", number: "4111 1111 1111 1234", exp_month: "08", exp_year: "2030", cvv: "123" } },
  { id: "eu", type: "identity", title: "Ana Souza", username: "Ana Souza",
    values: { full_name: "Ana Souza", cpf: "123.456.789-09", phone: "(11) 91234-5678", postal_code: "01310-100",
              address_line1: "Av. Paulista", address_number: "1000", neighborhood: "Bela Vista", city: "São Paulo", state: "SP" } },
];

async function start(state: Record<string, unknown> = {}): Promise<Env> {
  const dir = mkdtempSync(join(tmpdir(), "omapasswd-e2e-"));
  const profile = join(dir, "profile");
  mkdirSync(join(profile, "NativeMessagingHosts"), { recursive: true });
  const wrapper = join(dir, "host.sh");
  writeFileSync(wrapper, `#!/bin/sh\nexec "${process.execPath}" "${resolve(__dirname, "fake-host.mjs")}" "$@"\n`);
  chmodSync(wrapper, 0o755);
  writeFileSync(
    join(profile, "NativeMessagingHosts", "dev.omapasswd.json"),
    JSON.stringify({ name: "dev.omapasswd", description: "teste", path: wrapper, type: "stdio",
                     allowed_origins: [`chrome-extension://${EXT_ID}/`] }),
  );
  writeFileSync(join(dir, "state.json"), JSON.stringify({ locked: false, items: ITEMS, ...state }));
  const context = await (await import("@playwright/test")).chromium.launchPersistentContext(profile, {
    executablePath: CHROMIUM,
    headless: true,
    // Os testes conferem os textos em inglês; OMAPASSWD_E2E_LOCALE=pt-BR serve aos prints do README.
    locale: process.env.OMAPASSWD_E2E_LOCALE ?? "en-US",
    args: [`--disable-extensions-except=${EXT}`, `--load-extension=${EXT}`],
    env: { ...process.env, LANGUAGE: (process.env.OMAPASSWD_E2E_LOCALE ?? "en-US").replace("-", "_"),
           LANG: `${(process.env.OMAPASSWD_E2E_LOCALE ?? "en-US").replace("-", "_")}.UTF-8`, OMAPASSWD_FAKE_DIR: dir } as Record<string, string>,
  });
  const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent("serviceworker"));
  // Sites are served by the test, under their real-looking HTTPS addresses.
  await context.route(/https:\/\/[^/]+\/.*/, async (route) => {
    const url = new URL(route.request().url());
    const name = url.pathname.split("/").pop() || "login.html";
    const file = resolve(__dirname, "pages", name.endsWith(".html") ? name : `${name}.html`);
    if (!existsSync(file)) return route.fulfill({ status: 404, body: "" });
    await route.fulfill({ contentType: "text/html; charset=utf-8", body: readFileSync(file, "utf8") });
  });
  return { context, worker, dir, profile };
}

async function stop(env: Env): Promise<void> {
  await env.context.close();
  rmSync(env.dir, { recursive: true, force: true });
}

function calls(env: Env, method?: string): Array<{ method: string; params: any }> {
  const file = join(env.dir, "calls.jsonl");
  if (!existsSync(file)) return [];
  return readFileSync(file, "utf8")
    .trim()
    .split("\n")
    .filter(Boolean)
    .map((l) => JSON.parse(l))
    .filter((c) => !method || c.method === method);
}

/** With OMAPASSWD_SHOTS=<dir>, saves what the user would see. */
async function shot(page: Page, name: string): Promise<void> {
  const dir = process.env.OMAPASSWD_SHOTS;
  if (dir) await page.screenshot({ path: join(dir, `ext-${name}.png`) });
}

function menu(page: Page) {
  return page.frameLocator("omapasswd-menu iframe");
}

async function open(env: Env, url: string): Promise<Page> {
  const page = await env.context.newPage();
  await page.goto(url);
  await page.waitForTimeout(300);
  return page;
}

/** Where a menu row is on the page, for clicks that go through whatever the page put on top. */
async function rowPoint(page: Page): Promise<{ x: number; y: number }> {
  await expect(menu(page).locator("button.row").first()).toBeVisible();
  const box = await page.locator("omapasswd-menu").boundingBox();
  return { x: box!.x + 60, y: box!.y + 20 };
}

/** Asks the background to fill straight from the menu frame, skipping the menu's own visibility gate. */
async function chooseFromMenu(page: Page): Promise<{ ok: boolean; reason?: string }> {
  const frame = page.frames().find((f) => f.url().startsWith(`chrome-extension://${EXT_ID}/menu.html`))!;
  return frame.evaluate(() =>
    chrome.runtime.sendMessage({ type: "menu.choose", sessionId: location.hash.slice(1), vaultId: "v1", itemId: "gh" }),
  );
}

test("fills a login from the inline menu", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    await page.focus("#user");
    await expect(menu(page).locator("button.row")).toHaveCount(1);
    await expect(menu(page).locator(".title")).toHaveText("GitHub");
    await page.waitForTimeout(600);
    await shot(page, "menu");
    await menu(page).locator("button.row").click();
    await expect(page.locator("#user")).toHaveValue("ana");
    await expect(page.locator("#pass")).toHaveValue("senha-velha");
    expect(calls(env, "fill")[0].params.url).toBe("https://github.example/login");
    // The menu is gone after filling.
    await expect(page.locator("omapasswd-menu")).toHaveCount(0);
    // The field covered later by a page element: refused.
    await page.evaluate(() => {
      const c = document.createElement("div");
      c.textContent = "Atualize seu navegador";
      c.style.cssText = "position:absolute;left:30px;top:60px;width:400px;height:200px;background:#fff;pointer-events:none";
      document.body.appendChild(c);
    });
    await page.locator("#user").evaluate((el: HTMLInputElement) => { el.value = ""; el.blur(); });
    await page.waitForTimeout(900);
    await page.focus("#user");
    await expect(menu(page).locator("button.row")).toHaveCount(1);
    expect(await chooseFromMenu(page)).toEqual({ ok: false, reason: "field:covered" });
    await expect(page.locator("#user")).toHaveValue("");
  } finally {
    await stop(env);
  }
});

test("a lookalike domain gets no suggestion", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example.login-seguro.test/login");
    await page.focus("#user");
    await expect(menu(page).locator(".note")).toContainText("No logins");
  } finally {
    await stop(env);
  }
});

test("a transparent menu fills nothing", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    await page.addStyleTag({ content: "omapasswd-menu { opacity: 0.02 !important; }" });
    await page.focus("#user");
    const p = await rowPoint(page);
    await page.waitForTimeout(600);
    await page.mouse.click(p.x, p.y);
    await page.waitForTimeout(800);
    await expect(page.locator("#pass")).toHaveValue("");
    // The content script's own check refuses too (Firefox has no IntersectionObserver v2).
    expect(await chooseFromMenu(page)).toEqual({ ok: false, reason: "menu:transparent" });
    expect(calls(env, "fill")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("a banner over the menu fills nothing", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    await page.focus("#user");
    const p = await rowPoint(page);
    // The page opens its own popover on top of the menu, letting clicks through.
    await page.evaluate(({ x, y }) => {
      const b = document.createElement("div");
      b.setAttribute("popover", "manual");
      b.textContent = "Ganhe um prêmio! Clique aqui";
      b.style.cssText = `position:fixed;inset:auto;left:${x - 80}px;top:${y - 30}px;width:400px;height:90px;margin:0;background:#c00;color:#fff;font-size:22px;pointer-events:none;border:0`;
      document.body.appendChild(b);
      b.showPopover();
    }, p);
    await page.waitForTimeout(600);
    await page.mouse.click(p.x, p.y);
    await page.waitForTimeout(800);
    await expect(page.locator("#pass")).toHaveValue("");
    // Even with pointer-events: none, the forced user stylesheet exposes the banner.
    expect(await chooseFromMenu(page)).toEqual({ ok: false, reason: "menu:covered" });
    expect(calls(env, "fill")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("an invisible form gets no menu and nothing filled", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    await page.addStyleTag({ content: "#f { opacity: 0; }" });
    await page.focus("#user");
    await page.waitForTimeout(600);
    await expect(page.locator("omapasswd-menu")).toHaveCount(0);
    // Not even through the keyboard shortcut.
    await env.worker.evaluate(async () => {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      await chrome.tabs.sendMessage(tab.id!, { type: "shortcut" }).catch(() => {});
    });
    await page.waitForTimeout(800);
    await expect(page.locator("#pass")).toHaveValue("");
    expect(calls(env, "fill")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("the shortcut fills the only login", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    await page.bringToFront();
    await env.worker.evaluate(async () => {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
      await chrome.tabs.sendMessage(tab.id!, { type: "shortcut" });
    });
    await expect(page.locator("#pass")).toHaveValue("senha-velha");
  } finally {
    await stop(env);
  }
});

test("a card needs a click in the extension's window", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://loja.example/card");
    await page.focus("#num");
    await expect(menu(page).locator(".title")).toHaveText("Visa");
    await page.waitForTimeout(600);
    const confirm = env.context.waitForEvent("page");
    await menu(page).locator("button.row").click();
    const win = await confirm;
    await win.waitForLoadState();
    expect(win.url()).toContain(`chrome-extension://${EXT_ID}/confirm.html`);
    await win.setViewportSize({ width: 400, height: 260 });
    await shot(win, "confirm-card");
    // The click on the page alone filled nothing.
    await expect(page.locator("#num")).toHaveValue("");
    expect(calls(env, "fill")).toHaveLength(0);
    await win.locator("#ok").click();
    await expect(page.locator("#num")).toHaveValue("4111111111111234");
    await expect(page.locator("#exp")).toHaveValue("08/30");
    await expect(page.locator("#cvc")).toHaveValue("123");
  } finally {
    await stop(env);
  }
});

test("closing the confirmation window fills nothing", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://loja.example/card");
    await page.focus("#num");
    await page.waitForTimeout(700);
    const confirm = env.context.waitForEvent("page");
    await menu(page).locator("button.row").click();
    const win = await confirm;
    await win.waitForLoadState();
    await win.locator("#cancel").click();
    await page.waitForTimeout(500);
    await expect(page.locator("#num")).toHaveValue("");
    expect(calls(env, "fill")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("an address form is filled from an identity, without a confirmation window", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://loja.example/identity");
    await page.focus('[name="nome"]');
    await expect(menu(page).locator(".title")).toHaveText("Ana Souza");
    await page.waitForTimeout(600);
    await menu(page).locator("button.row").click();
    await expect(page.locator('[name="nome"]')).toHaveValue("Ana Souza");
    await expect(page.locator('[name="cpf"]')).toHaveValue("123.456.789-09");
    await expect(page.locator('[name="cep"]')).toHaveValue("01310-100");
    await expect(page.locator('[name="logradouro"]')).toHaveValue("Av. Paulista");
    await expect(page.locator('[name="numero"]')).toHaveValue("1000");
    await expect(page.locator('[name="bairro"]')).toHaveValue("Bela Vista");
    await expect(page.locator('[name="cidade"]')).toHaveValue("São Paulo");
    await expect(page.locator('[name="uf"]')).toHaveValue("SP");
    expect(calls(env, "fill")[0].params.kind).toBe("identity");
  } finally {
    await stop(env);
  }
});

test("the 2FA code is filled after confirming", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/two-factor");
    await page.focus("#otp");
    await page.waitForTimeout(700);
    const confirm = env.context.waitForEvent("page");
    await menu(page).locator("button.row").click();
    const win = await confirm;
    await win.waitForLoadState();
    await win.locator("#ok").click();
    await expect(page.locator("#otp")).toHaveValue("123456");
    expect(calls(env, "fill")[0].params.kind).toBe("totp");
  } finally {
    await stop(env);
  }
});

test("signup: generated password in both fields, then save the new login", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://novo.example/signup");
    await page.fill("#email", "ana@exemplo.com");
    await page.focus("#pw");
    await expect(menu(page).locator(".title").first()).toHaveText("Use a generated password");
    await shot(page, "menu-generate");
    await page.waitForTimeout(600);
    await menu(page).locator("button.row").first().click();
    await expect(page.locator("#pw")).toHaveValue("Gerada-Forte-123!xyzAB");
    await expect(page.locator("#pw2")).toHaveValue("Gerada-Forte-123!xyzAB");
    // Before sending, the generated password stays as a draft for this site.
    await page.reload();
    await page.waitForTimeout(300);
    await page.fill("#email", "ana@exemplo.com");
    await page.focus("#pw");
    await expect(menu(page).locator(".title")).toHaveText(["Use a generated password", "Use the password generated before"]);
    await page.waitForTimeout(600);
    await menu(page).locator("button.row").nth(1).click();
    await expect(page.locator("#pw2")).toHaveValue("Gerada-Forte-123!xyzAB");
    expect(calls(env, "generate")).toHaveLength(1);
    await page.click("#go");
    const bar = page.frameLocator("omapasswd-bar iframe");
    await expect(bar.locator("#heading")).toHaveText("Save this login?");
    await expect(bar.locator("#vault option")).toHaveCount(2);
    await shot(page, "save-bar");
    await bar.locator("#title").fill("Novo Exemplo");
    await bar.locator("#accept").click();
    await expect(page.locator("omapasswd-bar")).toHaveCount(0);
    const saved = calls(env, "save_login")[0].params;
    expect(saved).toMatchObject({ url: "https://novo.example/signup", username: "ana@exemplo.com",
                                  password: "Gerada-Forte-123!xyzAB", title: "Novo Exemplo", vault_id: "v1" });
  } finally {
    await stop(env);
  }
});

test("never for this site stops the offers", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://novo.example/signup");
    const send = (pw: string) =>
      page.evaluate((pw) => {
        for (const [id, v] of [["email", "ana@exemplo.com"], ["pw", pw], ["pw2", pw]]) {
          const el = document.getElementById(id) as HTMLInputElement;
          el.value = v;
          el.dispatchEvent(new Event("input", { bubbles: true }));
        }
        (document.getElementById("f") as HTMLFormElement).requestSubmit();
      }, pw);
    await send("minha-senha-1");
    const bar = page.frameLocator("omapasswd-bar iframe");
    await bar.locator("#never").click();
    await expect(page.locator("omapasswd-bar")).toHaveCount(0);
    await send("minha-senha-2");
    await page.waitForTimeout(800);
    await expect(page.locator("omapasswd-bar")).toHaveCount(0);
    expect(calls(env, "save_login")).toHaveLength(0);
    expect(calls(env, "check_login")).toHaveLength(2);
  } finally {
    await stop(env);
  }
});

test("a changed password offers the update", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/change");
    await page.fill("#old", "senha-velha");
    await page.fill("#new", "senha-nova-forte");
    await page.fill("#confirm", "senha-nova-forte");
    await page.click("#go");
    const bar = page.frameLocator("omapasswd-bar iframe");
    await expect(bar.locator("#heading")).toHaveText("Update the password?");
    await bar.locator("#accept").click();
    await expect(page.locator("omapasswd-bar")).toHaveCount(0);
    expect(calls(env, "update_login")[0].params).toMatchObject({ item_id: "gh", password: "senha-nova-forte" });
  } finally {
    await stop(env);
  }
});

test("popup: locked vault offers unlocking, then lists the site's logins", async () => {
  const env = await start({ locked: true });
  try {
    const page = await open(env, "https://github.example/login");
    const popup = await env.context.newPage();
    await popup.goto(`chrome-extension://${EXT_ID}/popup.html`);
    await expect(popup.locator("#state")).toContainText("locked");
    // Nome e versão instalada no cabeçalho.
    const version = JSON.parse(readFileSync(resolve(__dirname, "../package.json"), "utf8")).version;
    await expect(popup.locator(".brand")).toContainText("Omapasswd");
    await expect(popup.locator("#version")).toHaveText(`v${version}`);
    await popup.setViewportSize({ width: 340, height: 220 });
    await shot(popup, "popup-locked");
    await popup.locator("#state button").click();
    await expect(popup.locator("#vault")).toBeVisible();
    await shot(popup, "popup");
    void page;
  } finally {
    await stop(env);
  }
});

test("popup: searches the current site's logins, copies a password and locks", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://github.example/login");
    const popup = await env.context.newPage();
    await popup.goto(`chrome-extension://${EXT_ID}/popup.html`);
    // The popup reads the active tab: the site goes back to the front, as when the toolbar popup opens over it.
    await page.bringToFront();
    await popup.reload();
    await expect(popup.locator("#site")).toContainText("github.example");
    await expect(popup.locator("#items .row")).toHaveCount(1);
    await expect(popup.locator("#items .row .title")).toHaveText("GitHub");

    // Search filters the site's logins; nothing matches, then the login comes back.
    await popup.locator("#search").fill("zzz");
    await expect(popup.locator("#items .row .title")).toHaveCount(0);
    await popup.locator("#search").fill("ana");
    await expect(popup.locator("#items .row .title")).toHaveText("GitHub");

    // Copy goes through the host's fill for this site and item.
    await popup.locator("#items .row button.copy").nth(1).click();
    await expect(popup.locator("#copied")).not.toBeEmpty();
    const fill = calls(env, "fill").at(-1)!;
    expect(fill.params).toMatchObject({ url: "https://github.example/login", item_id: "gh" });
    await popup.setViewportSize({ width: 340, height: 260 });
    await shot(popup, "popup-site");

    // Lock asks the host to lock and the popup shows the locked state.
    await popup.locator("#lock").click();
    await expect.poll(() => calls(env, "lock").length).toBe(1);
    await expect(popup.locator("#state")).toContainText("locked");
  } finally {
    await stop(env);
  }
});

test("popup: also lists the site's passkeys, with nothing to copy", async () => {
  const env = await start({
    items: [],
    passkeys: [{ id: "pk1", rp_id: "github.example", user_name: "ana", credential_id: "c1" }],
  });
  try {
    const page = await open(env, "https://github.example/login");
    const popup = await env.context.newPage();
    await popup.goto(`chrome-extension://${EXT_ID}/popup.html`);
    await page.bringToFront();
    await popup.reload();
    await expect(popup.locator("#items .row .title")).toHaveText("github.example (ana)");
    await expect(popup.locator("#items .row .tag")).toHaveText("Passkey");
    await expect(popup.locator("#items .row button.copy")).toHaveCount(0);
    await popup.setViewportSize({ width: 340, height: 220 });
    await shot(popup, "popup-passkey");
  } finally {
    await stop(env);
  }
});

// ---- Passkeys ----

import { createHash, verify as verifySignature } from "node:crypto";

function passkeyPrompt(page: Page) {
  return page.frameLocator("omapasswd-passkey iframe");
}

function checkAssertion(reg: any, a: any): boolean {
  const msg = Buffer.concat([Buffer.from(a.authData, "base64url"), createHash("sha256").update(a.clientData).digest()]);
  return verifySignature("sha256", msg, { key: Buffer.from(reg.spki, "base64url"), format: "der", type: "spki" }, Buffer.from(a.signature, "base64url"));
}

async function registerWithPrompt(env: Env, page: Page, options: Record<string, unknown> = {}) {
  const pending = page.evaluate((o) => (window as any).register(o), options);
  await expect(passkeyPrompt(page).locator("#heading")).toContainText("Save a passkey for ana on rp.example");
  await page.waitForTimeout(600);
  await shot(page, "passkey-create");
  await passkeyPrompt(page).locator("#accept").click();
  return pending;
}

test("passkey: register and sign in on a relying party", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://rp.example/rp");
    const reg: any = await registerWithPrompt(env, page);
    // overridable: a page can replace the credential's methods, as GitHub's webauthn-json does.
    expect(reg).toMatchObject({ ok: true, isPKC: true, attachment: "platform", overridable: true });
    expect(JSON.parse(reg.clientData)).toMatchObject({ type: "webauthn.create", origin: "https://rp.example", crossOrigin: false });
    await expect(page.locator("omapasswd-passkey")).toHaveCount(0);
    expect(calls(env, "passkey.create")[0].params).toMatchObject({ rp_id: "rp.example", url: "https://rp.example/rp" });

    const pending = page.evaluate(() => (window as any).login());
    await expect(passkeyPrompt(page).locator("button.row")).toHaveCount(1);
    await page.waitForTimeout(600);
    await shot(page, "passkey-get");
    await passkeyPrompt(page).locator("button.row").click();
    const a: any = await pending;
    expect(a.ok).toBe(true);
    expect(a.overridable).toBe(true);
    expect(a.id).toBe(reg.id);
    expect(a.userHandle).toBe("usuario-1");
    expect(JSON.parse(a.clientData)).toMatchObject({ type: "webauthn.get", origin: "https://rp.example" });
    expect(checkAssertion(reg, a)).toBe(true);
  } finally {
    await stop(env);
  }
});

test("passkey: cancel rejects with NotAllowedError", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://rp.example/rp");
    const pending = page.evaluate(() => (window as any).register());
    await expect(passkeyPrompt(page).locator("#cancel")).toBeVisible();
    await passkeyPrompt(page).locator("#cancel").click();
    expect(await pending).toMatchObject({ ok: false, name: "NotAllowedError" });
    expect(calls(env, "passkey.create")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("passkey: use another device hands over to the browser without NotAllowedError", async () => {
  const env = await start();
  try {
    const page = await open(env, "https://rp.example/rp");
    // The browser's own authenticator (a virtual security key in this test).
    const cdp = await env.context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
      options: { protocol: "ctap2", transport: "usb", hasResidentKey: true, hasUserVerification: true, isUserVerified: true,
                 automaticPresenceSimulation: true },
    });
    const pending = page.evaluate(() => (window as any).register());
    await expect(passkeyPrompt(page).locator("#other")).toBeVisible();
    await page.waitForTimeout(600);
    await passkeyPrompt(page).locator("#other").click();
    const reg: any = await pending;
    expect(reg.ok, JSON.stringify(reg)).toBe(true);
    expect(reg.attachment).toBe("cross-platform");
    expect(calls(env, "passkey.create")).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("passkey: a site requiring verification triggers a re-verification", async () => {
  const env = await start({ uvExpired: true });
  try {
    const page = await open(env, "https://rp.example/rp");
    const reg: any = await registerWithPrompt(env, page, { uv: "required" });
    expect(reg.ok, JSON.stringify(reg)).toBe(true);
    expect(calls(env).map((c) => c.method).filter((m) => m.startsWith("passkey.create") || m === "reverify")).toEqual([
      "passkey.create", "reverify", "passkey.create",
    ]);
  } finally {
    await stop(env);
  }
});

test("passkey: another domain's RP ID and a public suffix are refused", async () => {
  const env = await start();
  try {
    const evil = await open(env, "https://evil.example/rp");
    expect(await evil.evaluate(() => (window as any).register({ rpId: "rp.example" }))).toMatchObject({ ok: false, name: "SecurityError" });
    expect(await evil.evaluate(() => (window as any).login({ rpId: "rp.example" }))).toMatchObject({ ok: false, name: "SecurityError" });
    const br = await open(env, "https://app.exemplo.com.br/rp");
    expect(await br.evaluate(() => (window as any).register({ rpId: "com.br" }))).toMatchObject({ ok: false, name: "SecurityError" });
    await expect(evil.locator("omapasswd-passkey")).toHaveCount(0);
    expect(calls(env).filter((c) => c.method.startsWith("passkey"))).toHaveLength(0);
  } finally {
    await stop(env);
  }
});

test("passkey: an iframe needs the page's permission and reports its top origin", async () => {
  const env = await start();
  try {
    const denied = await open(env, "https://loja.example/frame-host?src=https://rp.example/rp");
    await denied.waitForTimeout(500);
    const frame = denied.frames().find((f) => f.url().startsWith("https://rp.example/"))!;
    expect(await frame.evaluate(() => (window as any).register())).toMatchObject({ ok: false, name: "NotAllowedError" });
    expect(calls(env, "passkey.create")).toHaveLength(0);

    const allowed = await open(env, "https://loja.example/frame-host?src=https://rp.example/rp&allow=publickey-credentials-create");
    await allowed.waitForTimeout(500);
    const f2 = allowed.frames().find((f) => f.url().startsWith("https://rp.example/"))!;
    const pending = f2.evaluate(() => (window as any).register());
    // The prompt shows in the top page, out of the iframe's reach.
    await expect(passkeyPrompt(allowed).locator("#accept")).toBeVisible();
    await allowed.waitForTimeout(600);
    await passkeyPrompt(allowed).locator("#accept").click();
    const reg: any = await pending;
    expect(reg.ok, JSON.stringify(reg)).toBe(true);
    expect(JSON.parse(reg.clientData)).toMatchObject({ origin: "https://rp.example", crossOrigin: true, topOrigin: "https://loja.example" });
  } finally {
    await stop(env);
  }
});

test("passkey: conditional mediation offers the passkey in the username menu", async () => {
  const env = await start();
  try {
    const first = await open(env, "https://rp.example/rp");
    const reg: any = await registerWithPrompt(env, first);
    const page = await open(env, "https://rp.example/rp#conditional");
    await page.waitForTimeout(300);
    await page.focus("#user");
    await expect(menu(page).locator(".title", { hasText: "Passkey" })).toBeVisible();
    await page.waitForTimeout(600);
    await shot(page, "passkey-conditional");
    await menu(page).locator("button.row", { hasText: "Passkey" }).click();
    const a: any = await page.evaluate(() => (window as any).conditional);
    expect(a.ok, JSON.stringify(a)).toBe(true);
    expect(checkAssertion(reg, a)).toBe(true);
  } finally {
    await stop(env);
  }
});
