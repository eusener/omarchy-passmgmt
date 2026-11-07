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

export function manifest(target: Target, version: string): Record<string, unknown> {
  const base: Record<string, unknown> = {
    manifest_version: 3,
    name: "omapasswd",
    version,
    description: "Preenchimento automático e passkeys do omapasswd",
    permissions: ["nativeMessaging", "storage", "activeTab", "scripting"],
    host_permissions: ["<all_urls>"],
    action: { default_title: "omapasswd" },
  };
  if (target === "chromium") {
    base.background = { service_worker: "background.js", type: "module" };
    base.key = CHROMIUM_KEY;
  } else {
    base.background = { scripts: ["background.js"], type: "module" };
    base.browser_specific_settings = {
      gecko: { id: FIREFOX_ID, strict_min_version: "128.0" },
    };
  }
  return base;
}
