// The inline menu, an extension page inside the site (in the top layer). It
// only accepts a choice after it has been visible for a moment, and, where the
// browser supports IntersectionObserver v2, only while the browser itself
// says nothing covers it.

import browser from "webextension-polyfill";
import { renderSuggestion } from "../menu/suggestion";
import { canAct } from "./gate";
import { t } from "./i18n";

const sessionId = location.hash.slice(1);
const list = document.getElementById("list")!;
function resize(): void {
  void browser.runtime.sendMessage({ type: "menu.resize", sessionId, height: document.body.scrollHeight });
}

function note(text: string, cls = ""): void {
  const n = document.createElement("div");
  n.className = `note ${cls}`;
  n.textContent = text;
  list.appendChild(n);
}

async function act(message: Record<string, unknown>): Promise<void> {
  if (!canAct()) return;
  const r = (await browser.runtime.sendMessage({ ...message, sessionId })) as { ok: boolean; reason?: string };
  if (!r?.ok && r?.reason !== "cancelled") {
    list.replaceChildren();
    note(t("notFilled"), "warn");
    resize();
  }
}

function button(text: string, sub?: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "row";
  const main = document.createElement("span");
  main.className = "main";
  const title = document.createElement("span");
  title.className = "title";
  title.textContent = text;
  main.appendChild(title);
  if (sub) {
    const s = document.createElement("span");
    s.className = "username";
    s.textContent = sub;
    main.appendChild(s);
  }
  b.appendChild(main);
  return b;
}

async function load(): Promise<void> {
  const r = (await browser.runtime.sendMessage({ type: "menu.items", sessionId })) as any;
  list.replaceChildren();
  if (!r || r.error === "closed") return;
  if (r.state === "locked") {
    const b = button(t("unlockToFill"));
    b.onclick = async () => {
      await browser.runtime.sendMessage({ type: "unlock" });
      void load();
    };
    list.appendChild(b);
  } else if (r.state === "missing" || r.state === "unavailable") {
    note(t(r.state === "missing" ? "appMissingShort" : "appNotRunningShort"), "warn");
  } else if (r.kind === "new-password") {
    const b = button(t("useGenerated"), t("useGeneratedDetail"));
    b.onclick = () => act({ type: "menu.generate", reuse: false });
    list.appendChild(b);
    if (r.draft) {
      const d = button(t("useDraft"));
      d.onclick = () => act({ type: "menu.generate", reuse: true });
      list.appendChild(d);
    }
  } else if (r.items.length === 0 && !(r.passkeys ?? []).length) {
    note(t("nothingForSite", r.site ?? ""));
  } else {
    for (const pk of r.passkeys ?? []) {
      const b = button(t("passkeyRow"), pk.user_name || pk.title);
      b.onclick = () => act({ type: "menu.passkey", vaultId: pk.vault_id, itemId: pk.id });
      list.appendChild(b);
    }
    for (const item of r.items) {
      const label =
        r.kind === "card"
          ? { ...item, username: `${item.brand ?? ""} •••• ${item.last4 ?? ""}`.trim() }
          : r.kind === "totp"
            ? { ...item, username: `${t("twoFactorCode")} · ${item.username ?? ""}` }
            : item;
      const row = renderSuggestion(
        document,
        {
          id: item.id,
          vaultId: item.vault_id,
          title: label.title,
          username: label.username,
          vault: item.vault,
          frameDomain: item.frame_domain ?? undefined,
        },
        (key, arg) => t(key, arg),
      );
      row.classList.add("row");
      if (item.insecure) {
        const w = document.createElement("span");
        w.className = "frame";
        w.textContent = t("insecureWarning");
        row.appendChild(w);
      }
      row.onclick = () => act({ type: "menu.choose", vaultId: item.vault_id, itemId: item.id });
      list.appendChild(row);
    }
  }
  resize();
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void browser.runtime.sendMessage({ type: "menu.close", sessionId });
});
void load();
