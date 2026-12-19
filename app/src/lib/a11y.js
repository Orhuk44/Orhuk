// Accessibilité : garde le focus clavier dans une boîte de dialogue ouverte,
// puis le rend à l'élément d'origine à la fermeture.
const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

export function trap(node) {
  const before = document.activeElement;
  const items = () => [...node.querySelectorAll(FOCUSABLE)].filter((e) => e.offsetParent !== null || e === document.activeElement);
  queueMicrotask(() => {
    if (!node.contains(document.activeElement)) (items()[0] ?? node).focus?.();
  });
  function key(e) {
    if (e.key !== "Tab") return;
    const list = items();
    if (!list.length) return;
    const first = list[0], last = list[list.length - 1];
    if (e.shiftKey && (document.activeElement === first || !node.contains(document.activeElement))) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && (document.activeElement === last || !node.contains(document.activeElement))) { e.preventDefault(); first.focus(); }
  }
  document.addEventListener("keydown", key, true);
  return {
    destroy() {
      document.removeEventListener("keydown", key, true);
      if (before && document.contains(before)) before.focus?.({ preventScroll: true });
    },
  };
}
