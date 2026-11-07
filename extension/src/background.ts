// Background of the omapasswd extension. It is a service worker on Chromium
// and an event page on Firefox; the build picks the manifest form, the code
// is the same.
import browser from "webextension-polyfill";

export const NATIVE_HOST = "dev.omapasswd";

browser.runtime.onInstalled.addListener(() => {
  console.info("omapasswd extension installed");
});
