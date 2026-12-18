import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  CHROMIUM_ID,
  CHROMIUM_KEY,
  FIREFOX_ID,
  FIREFOX_UPDATE_URL,
  LEGACY_CHROMIUM_ID,
  chromiumIdFromKey,
  manifest,
  updatesJson,
} from "../src/manifest";
import { NATIVE_HOST } from "../src/native";

// The host manifests the package installs: the browser only finds the host if
// their name is the one the extension passes to connectNative.
describe("packaged native messaging manifests", () => {
  const host = (browser: string) =>
    JSON.parse(readFileSync(new URL(`../../pkgbuild/native-messaging/${browser}.json`, import.meta.url), "utf8"));

  it("use the name the extension connects to and allow only its ids", () => {
    expect(host("chromium").name).toBe(NATIVE_HOST);
    expect(host("firefox").name).toBe(NATIVE_HOST);
    // The packaged extension, and the copy loaded by hand with the old id until the next minor release.
    expect(host("chromium").allowed_origins).toEqual([
      `chrome-extension://${CHROMIUM_ID}/`,
      `chrome-extension://${LEGACY_CHROMIUM_ID}/`,
    ]);
    expect(host("firefox").allowed_extensions).toEqual([FIREFOX_ID]);
  });

  it("install the .crx under the extension's id", () => {
    const pkgbuild = readFileSync(new URL("../../pkgbuild/PKGBUILD", import.meta.url), "utf8");
    expect(pkgbuild).toMatch(new RegExp(`^_chromium_id=${CHROMIUM_ID}$`, "m"));
  });

  it("are installed under the same name", () => {
    const pkgbuild = readFileSync(new URL("../../pkgbuild/PKGBUILD", import.meta.url), "utf8");
    // Destination file names of the installed host manifests (Chromium dirs and Firefox).
    const installed = [...pkgbuild.matchAll(/\/(dev\.omapasswd[^/"\s]*\.json)"/g)].map((m) => m[1]);
    expect(installed).toHaveLength(2);
    for (const file of installed) expect(file).toBe(`${NATIVE_HOST}.json`);
  });
});

describe("chromium id", () => {
  it("is the one Chromium derives from the public key", async () => {
    expect(await chromiumIdFromKey(CHROMIUM_KEY)).toBe(CHROMIUM_ID);
    expect(manifest("chromium", "1.0.0").key).toBe(CHROMIUM_KEY);
  });
});

describe("manifest", () => {
  it("uses a service worker on Chromium", () => {
    const m = manifest("chromium", "1.0.0") as { background: Record<string, unknown> };
    expect(m.background.service_worker).toBe("background.js");
    expect(m.background.scripts).toBeUndefined();
  });

  it("uses an event page with a gecko id on Firefox", () => {
    const m = manifest("firefox", "1.0.0") as Record<string, any>;
    expect(m.background.scripts).toEqual(["background.js"]);
    expect(m.background.service_worker).toBeUndefined();
    expect(m.browser_specific_settings.gecko.id).toBe("extension@omapasswd.dev");
  });

  it("asks for native messaging", () => {
    expect((manifest("chromium", "1.0.0") as any).permissions).toContain("nativeMessaging");
  });
});

describe("manifest for the extension's features", () => {
  it("injects the content script in every frame and exposes only the menu and the save bar", () => {
    const m = manifest("chromium", "1.0.0") as Record<string, any>;
    expect(m.content_scripts[0]).toMatchObject({ all_frames: true, matches: ["<all_urls>"], js: ["content.js"] });
    expect(m.web_accessible_resources[0].resources).toEqual(["menu.html", "save.html", "passkey.html"]);
    expect(m.content_scripts[1]).toMatchObject({ js: ["webauthn.js"], world: "MAIN", run_at: "document_start" });
    expect(m.commands["fill-login"].suggested_key.default).toBe("Ctrl+Shift+L");
    expect(m.action.default_popup).toBe("popup.html");
  });

  it("points Firefox at the update manifest in the releases", () => {
    const m = manifest("firefox", "1.0.0") as Record<string, any>;
    expect(m.browser_specific_settings.gecko.update_url).toMatch(/^https:\/\/.*updates\.json$/);
  });
});

describe("updates.json for Firefox", () => {
  it("is served from the latest release of this repository", () => {
    expect(FIREFOX_UPDATE_URL).toBe("https://github.com/eusener/omarchy-passmgmt/releases/latest/download/updates.json");
  });

  it("points the extension id at the signed .xpi of the version's release", () => {
    expect(updatesJson("1.2.3")).toEqual({
      addons: {
        [FIREFOX_ID]: {
          updates: [
            {
              version: "1.2.3",
              update_link: "https://github.com/eusener/omarchy-passmgmt/releases/download/v1.2.3/omapasswd-1.2.3.xpi",
            },
          ],
        },
      },
    });
  });

  it("refuses a version that is not X.Y.Z", () => {
    expect(() => updatesJson("1.2")).toThrow();
    expect(() => updatesJson("1.2.3/../x")).toThrow();
  });
});
