// The inline menu, an extension page inside the site (in the top layer). It
// only accepts a choice after it has been visible for a moment, and, where the
// browser supports IntersectionObserver v2, only while the browser itself
// says nothing covers it.

import browser from "webextension-polyfill";
import { renderSuggestion } from "../menu/suggestion";
import { t } from "./i18n";

const sessionId = location.hash.slice(1);
const list = document.getElementById("list")!;
const MIN_VISIBLE_MS = 400;
let visibleSince = performance.now();
let trackVisibility = false;

try {
  const io = new IntersectionObserver(
    (entries) => {
      const e = entries[entries.length - 1] as IntersectionObserverEntry & { isVisible?: boolean };
      if (e.isVisible === undefined) return;
      trackVisibility = true;
      visibleSince = e.isVisible ? visibleSince || performance.now() : 0;
    },
    { trackVisibility: true, delay: 100 } as IntersectionObserverInit,
  );
  io.observe(document.body);
  // With visibility tracking, nothing counts until the browser confirms it.
  if ("isVisible" in IntersectionObserverEntry.prototype) visibleSince = 0;
} catch {
  /* Firefox: the content script checks remain */
}

function canAct(): boolean {
  return visibleSince > 0 && performance.now() - visibleSince >= MIN_VISIBLE_MS;
}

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
  } else if (r.items.length === 0) {
    note(t("nothingForSite", r.site ?? ""));
  } else {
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
