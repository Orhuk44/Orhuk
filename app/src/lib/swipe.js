// Geste de balayage sur écran tactile (Android) : à droite ou à gauche.
// L'élément suit le doigt, puis revient en place ; au-delà du seuil, l'action
// correspondante est lancée.
export function swipe(node, opts) {
  let o = opts;
  let x0 = 0, y0 = 0, dx = 0, active = false, horizontal = null, id = null;
  const TH = 80;
  function down(e) {
    if (e.pointerType !== "touch") return;
    x0 = e.clientX; y0 = e.clientY; dx = 0; active = true; horizontal = null; id = e.pointerId;
  }
  function move(e) {
    if (!active || e.pointerId !== id) return;
    const mx = e.clientX - x0, my = e.clientY - y0;
    if (horizontal === null && (Math.abs(mx) > 10 || Math.abs(my) > 10)) horizontal = Math.abs(mx) > Math.abs(my);
    if (!horizontal) return;
    dx = mx;
    node.style.transition = "none";
    node.style.transform = `translateX(${Math.max(-140, Math.min(140, dx))}px)`;
    node.dataset.swipe = dx > TH ? "right" : dx < -TH ? "left" : "";
  }
  function up(e) {
    if (!active || e.pointerId !== id) return;
    active = false;
    node.style.transition = "transform .2s";
    node.style.transform = "";
    node.dataset.swipe = "";
    if (horizontal && dx > TH) { o.onRight?.(); suppressClick(); }
    else if (horizontal && dx < -TH) { o.onLeft?.(); suppressClick(); }
  }
  // Après un balayage, le clic qui suit n'ouvre pas l'entrée.
  function suppressClick() {
    const stop = (ev) => { ev.stopPropagation(); ev.preventDefault(); };
    node.addEventListener("click", stop, { capture: true, once: true });
    setTimeout(() => node.removeEventListener("click", stop, { capture: true }), 400);
  }
  node.style.touchAction = "pan-y";
  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", up);
  return {
    update(n) { o = n; },
    destroy() {
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", up);
    },
  };
}
