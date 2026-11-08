// Fixed texts of the extension pages, from _locales (the browser's language).
import browser from "webextension-polyfill";

export function t(key: string, ...subs: string[]): string {
  return browser.i18n.getMessage(key, subs) || key;
}

/** Fills every element with data-i18n="key". */
export function translate(root: ParentNode = document): void {
  for (const el of Array.from(root.querySelectorAll<HTMLElement>("[data-i18n]"))) el.textContent = t(el.dataset.i18n!);
  for (const el of Array.from(root.querySelectorAll<HTMLElement>("[data-i18n-placeholder]"))) {
    el.setAttribute("placeholder", t(el.dataset.i18nPlaceholder!));
  }
}
