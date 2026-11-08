// Bar offering to save a new login or update a changed password.
import browser from "webextension-polyfill";
import { t, translate } from "./i18n";

const offerId = location.hash.slice(1);
const $ = (id: string) => document.getElementById(id)!;

async function main(): Promise<void> {
  translate();
  const o = (await browser.runtime.sendMessage({ type: "offer.get", offerId })) as any;
  if (!o) return;
  const title = $("title") as HTMLInputElement;
  const vault = $("vault") as HTMLSelectElement;
  if (o.status === "new") {
    $("heading").textContent = t("saveHeading");
    $("detail").textContent = t("saveDetail", o.username || "—", o.site);
    title.value = o.site;
    for (const v of o.targets ?? []) {
      const opt = document.createElement("option");
      opt.value = v.vault_id;
      opt.textContent = v.shared ? t("sharedVault", v.name) : v.name;
      vault.appendChild(opt);
    }
    vault.hidden = vault.options.length < 2;
    $("accept").textContent = t("save");
  } else {
    $("heading").textContent = t("updateHeading");
    $("detail").textContent = t("updateDetail", o.item?.title ?? o.site, o.item?.username || o.username || "—");
    $("fields").hidden = true;
    $("never").hidden = true;
    $("accept").textContent = t("update");
  }
  const answer = async (action: string) => {
    const r = (await browser.runtime.sendMessage({
      type: "offer.answer",
      offerId,
      action,
      title: title.value,
      vaultId: vault.value || undefined,
    })) as { ok: boolean; error?: string };
    if (!r.ok) $("error").textContent = r.error === "expired" ? t("offerExpired") : (r.error ?? "");
  };
  $("accept").onclick = () => answer(o.status === "new" ? "save" : "update");
  $("never").onclick = () => answer("never");
  $("dismiss").onclick = () => answer("dismiss");
}
void main();
