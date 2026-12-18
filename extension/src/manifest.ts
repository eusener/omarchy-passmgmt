// Builds the manifest for each browser. Firefox MV3 has no service worker
// background, it runs background.scripts as an event page instead.
export type Target = "chromium" | "firefox";

// Public half of the key that fixes the Chromium extension id, which the
// native messaging manifest allows. The private half signs the .crx the
// package installs (scripts/pack-crx.mjs); it is kept by the maintainer and
// in the CHROMIUM_CRX_KEY secret of the release workflow, never here.
export const CHROMIUM_KEY =
  "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAySvz9RrvwgDRMYoVlu6UQIwBEDwuTvrFoD0cmdd1/tEW6VsK2/wHKqSHXqeLT7I0YjsdQ9Wev+RYT28mYmPwxRVEapFP8cNe61CxnKiw6wQmpE2rYwFmbZHETRngtB7pPg5eD91xauuqvC7qhtG4NRZ6jSKhZaEEfZwm1eIM6lcsSGDKtFY3peOtlT3LnmR2JyvvanfcNooel3ZV0Xl+mBx3n6GdR+f1q1RKvc1RMYCN86+6x8O94Rr5WHHn/lrIXc8eoL0ZUb8bi3UcXxZ5ELRsLsd/r9KfqVW2NxR720qi+T1/DmJuviXfDSVtmcMNeySZuUfGhwADL2X2zYHXrwIDAQAB";
export const CHROMIUM_ID = "cjlgafjmohgphialochobbgifkkdbkin";

/** Id of the copies loaded by hand before the package installed the extension.
 * Its private key is lost; the host still accepts it until the next minor release. */
export const LEGACY_CHROMIUM_ID = "jplaacjndnnlppcdgafkfepeccmhibof";

/** The extension id Chromium derives from a public key (DER, base64): the first
 * 32 hex digits of its SHA-256, written with the letters a to p. */
export async function chromiumIdFromKey(keyBase64: string): Promise<string> {
  const { createHash } = await import("node:crypto");
  const hex = createHash("sha256").update(Buffer.from(keyBase64, "base64")).digest("hex").slice(0, 32);
  return [...hex].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join("");
}
export const FIREFOX_ID = "extension@omapasswd.dev";

/** GitHub releases that carry the pacman repository, the signed .xpi and updates.json. */
export const RELEASES_URL = "https://github.com/eusener/omarchy-passmgmt/releases";

/** Where Firefox looks for new signed versions (unlisted on AMO, served from the releases). */
export const FIREFOX_UPDATE_URL = `${RELEASES_URL}/latest/download/updates.json`;

/** File name of the signed .xpi attached to the release of a version. */
export function xpiName(version: string): string {
  return `omapasswd-${version}.xpi`;
}

/** The update manifest Firefox reads from FIREFOX_UPDATE_URL: it points at the .xpi of the release. */
export function updatesJson(version: string): Record<string, unknown> {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`invalid version: ${version}`);
  return {
    addons: {
      [FIREFOX_ID]: {
        updates: [{ version, update_link: `${RELEASES_URL}/download/v${version}/${xpiName(version)}` }],
      },
    },
  };
}

export function manifest(target: Target, version: string): Record<string, unknown> {
  const base: Record<string, unknown> = {
    manifest_version: 3,
    name: "Omapasswd",
    version,
    default_locale: "en",
    description: "__MSG_extDescription__",
    permissions: ["nativeMessaging", "storage", "activeTab", "scripting", "clipboardWrite", "clipboardRead"],
    host_permissions: ["<all_urls>"],
    icons: { 16: "icons/icon-16.png", 32: "icons/icon-32.png", 48: "icons/icon-48.png", 128: "icons/icon-128.png" },
    action: {
      default_title: "Omapasswd",
      default_popup: "popup.html",
      default_icon: { 16: "icons/icon-16.png", 32: "icons/icon-32.png" },
    },
    content_scripts: [
      // document_start: the passkey bridge must listen before the page sends a conditional request on load.
      { matches: ["<all_urls>"], js: ["content.js"], all_frames: true, match_about_blank: true, run_at: "document_start" },
      // Passkeys: navigator.credentials is wrapped in the page's world before its scripts run.
      {
        matches: ["<all_urls>"],
        js: ["webauthn.js"],
        all_frames: true,
        match_about_blank: true,
        run_at: "document_start",
        world: "MAIN",
      },
    ],
    // Only the menu, the save bar and the passkey prompt are embedded in sites.
    web_accessible_resources: [{ resources: ["menu.html", "save.html", "passkey.html"], matches: ["<all_urls>"] }],
    commands: {
      "fill-login": { suggested_key: { default: "Ctrl+Shift+L" }, description: "__MSG_fillLoginCommand__" },
    },
  };
  if (target === "chromium") {
    base.background = { service_worker: "background.js", type: "module" };
    base.key = CHROMIUM_KEY;
  } else {
    base.background = { scripts: ["background.js"], type: "module" };
    base.browser_specific_settings = {
      gecko: { id: FIREFOX_ID, strict_min_version: "128.0", update_url: FIREFOX_UPDATE_URL },
    };
  }
  return base;
}
