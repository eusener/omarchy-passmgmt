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
