// Confirmation window for cards and 2FA codes: a click on the page alone
// never fills them.
import browser from "webextension-polyfill";
import { t, translate } from "./i18n";

const id = location.hash.slice(1);
const $ = (x: string) => document.getElementById(x)!;

async function main(): Promise<void> {
  translate();
  const info = (await browser.runtime.sendMessage({ type: "confirm.get", id })) as Record<string, string> | null;
  if (!info) {
    window.close();
    return;
  }
  const card = info.kind === "card";
  $("question").textContent = t(card ? "confirmCard" : "confirmTotp", info.site);
  $("title").textContent = info.title;
  $("detail").textContent = info.detail;
  $("why").textContent = t("confirmWhy");
  $("ok").textContent = t(card ? "fillCard" : "fillCode");
  $("ok").onclick = () => browser.runtime.sendMessage({ type: "confirm.answer", id, ok: true });
  $("cancel").onclick = () => browser.runtime.sendMessage({ type: "confirm.answer", id, ok: false });
  ($("ok") as HTMLButtonElement).focus();
}
void main();
