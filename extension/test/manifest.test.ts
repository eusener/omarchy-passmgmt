import { describe, expect, it } from "vitest";
import { manifest } from "../src/manifest";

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
