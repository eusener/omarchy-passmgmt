// Toolbar popup: connection state, the current site's logins, copy and lock.
import browser from "webextension-polyfill";
import { t, translate } from "./i18n";

const $ = (x: string) => document.getElementById(x)!;

/** Chromium and Firefox in Flatpak or Snap can't start native hosts. */
function flatpakHint(): string {
  return t("flatpakHint");
}

function code(text: string): HTMLElement {
  const c = document.createElement("code");
  c.textContent = text;
  return c;
}

function para(text: string, cls = ""): HTMLElement {
  const p = document.createElement("div");
  p.className = cls;
  p.textContent = text;
  return p;
}

async function render(): Promise<void> {
  translate();
  const s = (await browser.runtime.sendMessage({ type: "status" })) as { state: string; message?: string };
  const state = $("state");
  state.replaceChildren();
  state.hidden = s.state === "ok";
  $("vault").hidden = s.state !== "ok";
  $("lock").hidden = s.state !== "ok";
  if (s.state === "missing") {
    state.append(
      para(t("appMissing")),
      code("bin/install"),
      para(t("appMissingAfter"), "muted"),
      para(flatpakHint(), "warn"),
    );
    return;
  }
  if (s.state === "unavailable") {
    state.append(para(t("appNotRunning")), code("systemctl --user start omapasswd.socket"), para(s.message ?? "", "muted"));
    return;
  }
  if (s.state === "locked") {
    const b = document.createElement("button");
    b.className = "primary";
    b.textContent = t("unlock");
    b.onclick = async () => {
      b.disabled = true;
      await browser.runtime.sendMessage({ type: "unlock" });
      void render();
    };
    state.append(para(t("lockedPopup")), b);
    return;
  }
  const r = (await browser.runtime.sendMessage({ type: "popup.suggest" })) as { items: any[]; site: string };
  $("site").textContent = r.site ? t("loginsFor", r.site) : t("noSite");
  const draw = () => {
    const q = ($("search") as HTMLInputElement).value.toLowerCase();
    const items = $("items");
    items.replaceChildren();
    const shown = r.items.filter((i) => `${i.title} ${i.username ?? ""}`.toLowerCase().includes(q));
    if (shown.length === 0 && r.site) items.append(para(t("nothingForSite", r.site), "muted row"));
    for (const i of shown) {
      const row = document.createElement("div");
      row.className = "row";
      const main = document.createElement("span");
      main.className = "main";
      main.append(para(i.title, "title"), para(i.username ?? "", "username"));
      row.append(main);
      if (i.passkey) {
        // Nada a copiar: o site pede a passkey quando você escolhe entrar com ela.
        const tag = para(t("passkeyTag"), "tag");
        tag.title = t("passkeyHint");
        row.append(tag);
        items.append(row);
        continue;
      }
      for (const field of ["username", "password"]) {
        const b = document.createElement("button");
        b.className = "flat copy";
        b.textContent = t(field === "username" ? "copyUser" : "copyPassword");
        b.onclick = async () => {
          const v = (await browser.runtime.sendMessage({ type: "popup.value", vaultId: i.vault_id, itemId: i.id, field })) as string | null;
          if (v === null) return;
          await navigator.clipboard.writeText(v);
          $("copied").textContent = t("copied");
          // The clipboard is cleared again after 30 s if it still holds this value.
          if (field === "password") {
            setTimeout(async () => {
              try {
                if ((await navigator.clipboard.readText()) === v) await navigator.clipboard.writeText("");
              } catch {
                /* the popup closed */
              }
            }, 30_000);
          }
        };
        row.append(b);
      }
      items.append(row);
    }
  };
  ($("search") as HTMLInputElement).oninput = draw;
  draw();
}

// A versão instalada, ao lado do nome (ajuda a conferir se a extensão foi atualizada).
$("version").textContent = `v${browser.runtime.getManifest().version}`;

$("lock").onclick = async () => {
  await browser.runtime.sendMessage({ type: "lock" });
  void render();
};
void render();
