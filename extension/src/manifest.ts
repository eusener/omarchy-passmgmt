// Builds the manifest for each browser. Firefox MV3 has no service worker
// background, it runs background.scripts as an event page instead.
export type Target = "chromium" | "firefox";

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
  } else {
    base.background = { scripts: ["background.js"], type: "module" };
    base.browser_specific_settings = {
      gecko: { id: "extension@omapasswd.dev", strict_min_version: "128.0" },
    };
  }
  return base;
}
