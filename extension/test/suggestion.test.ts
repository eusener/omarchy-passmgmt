// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderSuggestion, type Suggestion } from "../src/menu/suggestion";

const t = (key: string, arg: string) => (key === "sharedVault" ? `Cofre compartilhado ${arg}` : `Preenche ${arg}`);

const base: Suggestion = {
  id: "i1",
  vaultId: "v1",
  title: "Netflix",
  username: "familia@exemplo.com",
  vault: { name: "Pessoal", shared: false },
};

describe("suggestion row", () => {
  it("shows only title and username for a personal vault", () => {
    const row = renderSuggestion(document, base, t);
    expect(row.querySelector(".title")?.textContent).toBe("Netflix");
    expect(row.querySelector(".username")?.textContent).toBe("familia@exemplo.com");
    expect(row.querySelector(".vault")).toBeNull();
    expect(row.querySelector("svg")).toBeNull();
  });

  it("shows the shared vault's name and icon", () => {
    const row = renderSuggestion(document, { ...base, vaultId: "v2", vault: { name: "Família", shared: true } }, t);
    const vault = row.querySelector(".vault.shared");
    expect(vault?.querySelector(".vault-name")?.textContent).toBe("Família");
    expect(vault?.querySelector("svg.shared-icon")).not.toBeNull();
    expect(row.getAttribute("aria-label")).toBe("Netflix, familia@exemplo.com, Cofre compartilhado Família");
    expect(row.dataset.vaultId).toBe("v2");
  });

  it("never interprets vault data as HTML", () => {
    const evil = '<img src=x onerror="alert(1)">';
    const row = renderSuggestion(document, { ...base, title: evil, vault: { name: evil, shared: true } }, t);
    expect(row.querySelector("img")).toBeNull();
    expect(row.querySelector(".title")?.textContent).toBe(evil);
    expect(row.querySelector(".vault-name")?.textContent).toBe(evil);
  });

  it("names the frame's domain when it differs from the page", () => {
    const row = renderSuggestion(document, { ...base, frameDomain: "login.exemplo.com" }, t);
    expect(row.querySelector(".frame")?.textContent).toBe("Preenche login.exemplo.com");
  });
});
