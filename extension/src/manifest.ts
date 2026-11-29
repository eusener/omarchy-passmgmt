// Builds the manifest for each browser. Firefox MV3 has no service worker
// background, it runs background.scripts as an event page instead.
export type Target = "chromium" | "firefox";

// Public half of the key that fixes the Chromium extension id
// (jplaacjndnnlppcdgafkfepeccmhibof), which the native messaging manifest
// allows. Only a .crx needs the private half, and omapasswd doesn't ship one.
export const CHROMIUM_KEY =
  "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA1FSRfoX3pctgbJqmPB7FFUttz+rSnqz1wcElymNthCVAhBFm6E07/Ht3pkE9vBG6Gnqygg6KbvzyoFGuomdl+FBg0UV4VjWvkODitnKW8cECaAywlt2DcuFxyyZJ5n4hBBNWBni1N9dGOGA7QuUgIsx3XzmhtEQha/1xAgT+UYKM0MS1hH9KNfrfHji4NlDy191te2RyMVHONTbhIE1VK65uxUDSKQS8T+245JHQljUSvY/JabBAViw6t6P4gl9YUl5FMDqOdU3PG60+itP4tisK9yHE1ZrsIcAf2fAyNo7SbjsFc98/5bG0+7zvyw3G0odtPM2G9u9+YUg/P3OjJwIDAQAB";
export const CHROMIUM_ID = "jplaacjndnnlppcdgafkfepeccmhibof";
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
