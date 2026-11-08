// Passkey confirmation, shown in the tab itself (top layer) so the tab keeps
// its focus and "use another device" can still hand the request to the
// browser's own flow.
import browser from "webextension-polyfill";
import { canAct } from "./gate";
import { t, translate } from "./i18n";

const promptId = location.hash.slice(1);
const $ = (x: string) => document.getElementById(x)!;

async function answer(action: string, extra: Record<string, unknown> = {}): Promise<void> {
  if (action !== "cancel" && !canAct()) return;
  $("error").textContent = "";
  const r = (await browser.runtime.sendMessage({ type: "passkey.prompt.answer", promptId, action, ...extra })) as {
    ok: boolean;
    error?: string;
  } | null;
  if (r && !r.ok && r.error) $("error").textContent = r.error;
  if (action === "unlock") void load();
}

function row(title: string, sub: string, onclick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "row";
  const main = document.createElement("span");
  main.className = "main";
  const a = document.createElement("span");
  a.className = "title";
  a.textContent = title;
  const c = document.createElement("span");
  c.className = "username";
  c.textContent = sub;
  main.append(a, c);
  b.append(main);
  b.onclick = onclick;
  return b;
}

async function load(): Promise<void> {
  translate();
  const info = (await browser.runtime.sendMessage({ type: "passkey.prompt.get", promptId })) as any;
  if (!info) return;
  const accept = $("accept") as HTMLButtonElement;
  const vault = $("vault") as HTMLSelectElement;
  const list = $("list");
  list.replaceChildren();
  accept.hidden = true;
  vault.hidden = true;
  if (info.locked) {
    $("heading").textContent = t("passkeyLocked", info.rp);
    $("detail").textContent = "";
    accept.hidden = false;
    accept.textContent = t("unlock");
    accept.onclick = () => answer("unlock");
    return;
  }
  if (info.kind === "create") {
    $("heading").textContent = t("passkeySaveHeading", info.user || "—", info.rp);
    $("detail").textContent = t("passkeySaveDetail");
    vault.replaceChildren();
    for (const v of info.targets ?? []) {
      const o = document.createElement("option");
      o.value = v.vault_id;
      o.textContent = v.shared ? t("sharedVault", v.name) : v.name;
      vault.appendChild(o);
    }
    vault.hidden = vault.options.length < 2;
    accept.hidden = false;
    accept.textContent = t("passkeySave");
    accept.onclick = () => answer("save", { vaultId: vault.value || undefined });
  } else {
    $("heading").textContent = t("passkeyUseHeading", info.rp);
    $("detail").textContent = "";
    for (const p of info.list ?? []) {
      const name = p.user_display_name || p.user_name || p.title;
      const sub = p.user_display_name && p.user_name !== p.user_display_name ? p.user_name : (p.vault?.name ?? "");
      list.appendChild(row(name, sub, () => answer("use", { vaultId: p.vault_id, itemId: p.id })));
    }
  }
}

$("other").onclick = () => answer("other");
$("cancel").onclick = () => answer("cancel");
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void answer("cancel");
});
void load();
