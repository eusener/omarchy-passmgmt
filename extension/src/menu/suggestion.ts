// One row of the inline menu: the login's title and username and, for an
// item in a shared vault, the vault's name with a "shared" icon, so the user
// knows the password belongs to more people. When the request came from a
// frame whose domain differs from the page's, the row also shows that domain.
//
// Everything that comes from the vault is set with textContent, never as HTML.

export interface Suggestion {
  id: string;
  vaultId: string;
  title: string;
  username?: string;
  vault: { name: string; shared: boolean };
  /** Domain of the frame that will be filled, when it isn't the page's. */
  frameDomain?: string;
}

const SVG_NS = "http://www.w3.org/2000/svg";

/** The same two-people icon the desktop app uses for shared vaults. */
function sharedIcon(doc: Document): SVGSVGElement {
  const svg = doc.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("width", "14");
  svg.setAttribute("height", "14");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "shared-icon");
  const shapes: Array<[string, Record<string, string>]> = [
    ["circle", { cx: "6", cy: "5.5", r: "2.5" }],
    ["path", { d: "M1.5 13.5c0-2.5 2-4 4.5-4s4.5 1.5 4.5 4" }],
    ["circle", { cx: "11.5", cy: "5", r: "2" }],
    ["path", { d: "M11 9.6c2 0 3.5 1.3 3.5 3.4" }],
  ];
  for (const [tag, attrs] of shapes) {
    const el = doc.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    el.setAttribute("fill", "none");
    el.setAttribute("stroke", "currentColor");
    el.setAttribute("stroke-width", "1.4");
    el.setAttribute("stroke-linecap", "round");
    svg.appendChild(el);
  }
  return svg;
}

function span(doc: Document, cls: string, text: string): HTMLSpanElement {
  const el = doc.createElement("span");
  el.className = cls;
  el.textContent = text;
  return el;
}

/** Builds the row. `t` translates the few fixed words. */
export function renderSuggestion(
  doc: Document,
  s: Suggestion,
  t: (key: "sharedVault" | "fillsFrame", arg: string) => string,
): HTMLButtonElement {
  const row = doc.createElement("button");
  row.type = "button";
  row.className = "suggestion";
  row.dataset.itemId = s.id;
  row.dataset.vaultId = s.vaultId;

  const main = doc.createElement("span");
  main.className = "main";
  main.appendChild(span(doc, "title", s.title));
  if (s.username) main.appendChild(span(doc, "username", s.username));
  row.appendChild(main);

  if (s.vault.shared) {
    const vault = doc.createElement("span");
    vault.className = "vault shared";
    vault.title = t("sharedVault", s.vault.name);
    vault.appendChild(sharedIcon(doc));
    vault.appendChild(span(doc, "vault-name", s.vault.name));
    row.appendChild(vault);
  }
  if (s.frameDomain) row.appendChild(span(doc, "frame", t("fillsFrame", s.frameDomain)));

  const label = [s.title, s.username, s.vault.shared ? t("sharedVault", s.vault.name) : ""]
    .filter(Boolean)
    .join(", ");
  row.setAttribute("aria-label", label);
  return row;
}
