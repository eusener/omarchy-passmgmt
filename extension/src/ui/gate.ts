// Click gate for extension pages embedded in sites (inline menu, passkey
// prompt): a choice only counts after the page has been visible for a
// moment and, where the browser supports IntersectionObserver v2, while the
// browser itself says nothing covers it.

const MIN_VISIBLE_MS = 400;
let visibleSince = performance.now();

try {
  const io = new IntersectionObserver(
    (entries) => {
      const e = entries[entries.length - 1] as IntersectionObserverEntry & { isVisible?: boolean };
      if (e.isVisible === undefined) return;
      visibleSince = e.isVisible ? visibleSince || performance.now() : 0;
    },
    { trackVisibility: true, delay: 100 } as IntersectionObserverInit,
  );
  const start = () => io.observe(document.body);
  if (document.body) start();
  else document.addEventListener("DOMContentLoaded", start);
  // With visibility tracking, nothing counts until the browser confirms it.
  if ("isVisible" in IntersectionObserverEntry.prototype) visibleSince = 0;
} catch {
  /* Firefox: the content script's checks remain */
}

export function canAct(): boolean {
  return visibleSince > 0 && performance.now() - visibleSince >= MIN_VISIBLE_MS;
}
