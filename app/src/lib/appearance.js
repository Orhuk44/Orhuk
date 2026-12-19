// Apparence propre à cet appareil : thème, couleur d'accent, taille du texte,
// mode compact et animations. Rangée dans localStorage, appliquée au <html>.

export const THEMES = [
  ["sombre", "Sombre"],
  ["clair", "Clair"],
  ["auto", "Comme le système"],
  ["oled", "Noir (OLED)"],
  ["contraste", "Contraste élevé"],
];

export const ACCENTS = [
  ["#6c8cff", "Bleu"],
  ["#9b6cff", "Violet"],
  ["#e0609a", "Rose"],
  ["#ff7a45", "Orange"],
  ["#3ecf8e", "Vert"],
  ["#2fb8d4", "Turquoise"],
];

export const SIZES = [
  [90, "Petit"],
  [100, "Normal"],
  [115, "Grand"],
  [130, "Très grand"],
];

const DEFAULTS = { theme: "sombre", accent: "#6c8cff", textSize: 100, compact: false, motion: "auto", logos: true };

export function getAppearance() {
  const a = { ...DEFAULTS };
  try { Object.assign(a, JSON.parse(localStorage.getItem("apparence") || "{}")); } catch {}
  // Ancien réglage (versions < 2.0).
  if (!localStorage.getItem("apparence") && localStorage.getItem("theme") === "clair") a.theme = "clair";
  return a;
}

export function setAppearance(patch) {
  const a = { ...getAppearance(), ...patch };
  localStorage.setItem("apparence", JSON.stringify(a));
  localStorage.setItem("theme", a.theme === "clair" ? "clair" : "sombre");
  applyAppearance(a);
  return a;
}

// Couleur d'accent plus foncée (survol des boutons).
function darker(hex, k = 0.82) {
  const n = parseInt(hex.slice(1), 16);
  const c = [n >> 16, (n >> 8) & 255, n & 255].map((v) => Math.round(v * k));
  return "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
}

let media;
export function applyAppearance(a = getAppearance()) {
  const root = document.documentElement;
  let theme = a.theme;
  if (theme === "auto") {
    media ??= window.matchMedia?.("(prefers-color-scheme: light)");
    theme = media?.matches ? "clair" : "sombre";
    if (window.matchMedia?.("(prefers-contrast: more)").matches) theme = "contraste";
    if (media && !media.__cf) {
      media.__cf = true;
      media.addEventListener?.("change", () => getAppearance().theme === "auto" && applyAppearance());
    }
  }
  root.dataset.theme = theme;
  // Le thème contraste élevé garde ses propres couleurs.
  if (theme !== "contraste" && /^#[0-9a-f]{6}$/i.test(a.accent)) {
    const accent = theme === "clair" ? darker(a.accent, 0.85) : a.accent;
    root.style.setProperty("--accent", accent);
    root.style.setProperty("--accent2", darker(accent));
  } else {
    root.style.removeProperty("--accent");
    root.style.removeProperty("--accent2");
  }
  // Agrandit toute l'interface (les tailles sont en px dans les composants).
  const z = (Number(a.textSize) || 100) / 100;
  root.style.zoom = z === 1 ? "" : String(z);
  root.classList.toggle("compact", !!a.compact);
  root.classList.toggle("no-motion", a.motion === "reduce");
}
