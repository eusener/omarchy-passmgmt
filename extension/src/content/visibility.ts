// Is an element really visible to the user right now? Checked on the field
// and on the extension's own menu before anything is filled, so a page that
// hides its form, makes the menu transparent or covers it with a fake banner
// gets nothing.
//
// The background forces `pointer-events: auto` with a user-origin stylesheet
// while this runs, so an overlay with `pointer-events: none` still shows up in
// `elementsFromPoint`.

export interface Verdict {
  ok: boolean;
  reason?: "size" | "offscreen" | "hidden" | "transparent" | "covered" | "missing";
}

function parentOf(el: Element): Element | null {
  if (el.parentElement) return el.parentElement;
  const root = el.getRootNode();
  return root instanceof ShadowRoot ? root.host : null;
}

/** Product of the opacity of the element and all its ancestors (through shadow hosts). */
export function effectiveOpacity(el: Element): number {
  let opacity = 1;
  for (let e: Element | null = el; e; e = parentOf(e)) {
    const style = getComputedStyle(e);
    opacity *= Number.parseFloat(style.opacity || "1");
    if (style.visibility === "hidden" || style.visibility === "collapse") return 0;
    if (style.filter.includes("opacity(0")) return 0;
  }
  return opacity;
}

function alpha(color: string): number {
  if (!color || color === "transparent") return 0;
  const m = color.match(/rgba?\(([^)]+)\)/);
  if (!m) return 1;
  const parts = m[1].split(/[,\s/]+/).filter(Boolean);
  return parts.length >= 4 ? Number.parseFloat(parts[3]) : 1;
}

const MEDIA = new Set(["IMG", "VIDEO", "CANVAS", "SVG", "IFRAME", "PICTURE", "OBJECT", "EMBED"]);

/** Does this element paint something the user would see on top of the target? */
function paints(el: Element): boolean {
  if (effectiveOpacity(el) < 0.1) return false;
  if (MEDIA.has(el.tagName.toUpperCase())) return true;
  const style = getComputedStyle(el);
  if (alpha(style.backgroundColor) > 0.1 || (style.backgroundImage && style.backgroundImage !== "none")) return true;
  if (style.boxShadow && style.boxShadow !== "none" && style.boxShadow.includes("inset")) return true;
  return Array.from(el.childNodes).some((n) => n.nodeType === Node.TEXT_NODE && (n.textContent ?? "").trim() !== "");
}

function isLabelOf(el: Element, target: Element): boolean {
  return el instanceof HTMLLabelElement && (el.control === target || el.contains(target));
}

/**
 * Checks `target` (a page field, or the host element of the extension menu).
 * `minSize` keeps 1×1 pixel fields out. `corners` also tests near each corner
 * (for the menu, which nothing may cover); a field only at its center and
 * left side, since sites put "show password" buttons over its right end.
 */
export function checkVisible(target: Element, { minSize = 8, corners = false } = {}): Verdict {
  if (!target.isConnected) return { ok: false, reason: "missing" };
  const doc = target.ownerDocument;
  const win = doc.defaultView!;
  const r = target.getBoundingClientRect();
  if (r.width < minSize || r.height < minSize) return { ok: false, reason: "size" };
  const cx = r.left + r.width / 2;
  const cy = r.top + r.height / 2;
  if (cx < 0 || cy < 0 || cx > win.innerWidth || cy > win.innerHeight) return { ok: false, reason: "offscreen" };
  const cv = (target as Element & { checkVisibility?: (o: object) => boolean }).checkVisibility;
  if (cv && !cv.call(target, { opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true })) {
    return { ok: false, reason: "hidden" };
  }
  if (effectiveOpacity(target) < 0.9) return { ok: false, reason: "transparent" };
  // Several points, not only the center: a banner can cover part of the menu.
  const points: Array<[number, number]> = corners
    ? [
        [cx, cy],
        [r.left + 4, r.top + 4],
        [r.right - 4, r.top + 4],
        [r.left + 4, r.bottom - 4],
        [r.right - 4, r.bottom - 4],
      ]
    : [
        [cx, cy],
        [r.left + Math.min(12, r.width / 4), cy],
      ];
  for (const [x, y] of points) {
    if (x < 0 || y < 0 || x > win.innerWidth || y > win.innerHeight) continue;
    const stack = doc.elementsFromPoint(x, y);
    const at = stack.findIndex((e) => e === target || target.contains(e));
    if (at < 0) return { ok: false, reason: "covered" };
    for (const e of stack.slice(0, at)) {
      if (e.contains(target) || isLabelOf(e, target)) continue;
      if (paints(e)) return { ok: false, reason: "covered" };
    }
  }
  return { ok: true };
}
