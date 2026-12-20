// Mise à jour automatique : l'app télécharge et vérifie la nouvelle version
// toute seule, sans passer par la page de téléchargement.
// - Windows installé : plugin updater de Tauri (installeur NSIS/MSI signé).
// - Windows portable : l'exe est remplacé, la nouvelle version démarre au prochain lancement.
// - Android : l'APK est téléchargé, Android demande une seule confirmation pour l'installer.
import { call, notify, systemNotify } from "../api.svelte.js";

/** Mise à jour prête : { version, mode } ; mode = "installer" | "portable" | "android". */
export const pending = $state({ version: "", mode: "", busy: "" });
let installerUpdate = null; // objet Update du plugin (version installée)

export const autoEnabled = () => localStorage.getItem("majAuto") !== "0";
export const setAutoEnabled = (on) => localStorage.setItem("majAuto", on ? "1" : "0");

function newer(a, b) {
  const pa = a.split(".").map(Number), pb = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
  return false;
}

// Télécharge et prépare la version `info.latest`. Renvoie true si elle est prête.
async function prepare(info) {
  if (pending.version === info.latest) return true;
  if (info.mode === "installer") {
    const { check } = await import("@tauri-apps/plugin-updater");
    const up = await check();
    if (!up) return false;
    await up.download();
    installerUpdate = up;
  } else if (info.mode === "portable" || info.mode === "android") {
    await call("download_update", { version: info.latest });
  } else {
    return false;
  }
  pending.version = info.latest;
  pending.mode = info.mode;
  return true;
}

function readyMessage() {
  if (pending.mode === "portable") return `Coffre-fort ${pending.version} est installée : elle sera utilisée au prochain démarrage.`;
  if (pending.mode === "android") return `Coffre-fort ${pending.version} est téléchargée : appuie sur « Installer » pour la mettre en place.`;
  return `Coffre-fort ${pending.version} est téléchargée : redémarre l'app pour l'installer.`;
}

/** Termine la mise à jour : redémarre (Windows) ou ouvre l'installeur (Android). */
export async function applyUpdate() {
  pending.busy = "Installation…";
  try {
    if (pending.mode === "installer" && installerUpdate) {
      await installerUpdate.install();
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } else {
      const r = await call("apply_update");
      if (r === "permission")
        notify("Autorise Coffre-fort à installer des applications, puis reviens et appuie à nouveau sur « Installer »");
    }
  } catch (e) {
    notify(`Mise à jour impossible : ${e}`, "error");
  } finally {
    pending.busy = "";
  }
}

export async function checkForUpdate(manual = false, onProgress = () => {}) {
  let info;
  try { info = await call("update_info"); } catch (e) { if (manual) notify(e, "error"); return null; }
  if (!info.latest) { if (manual) notify("Impossible de joindre GitHub pour vérifier les versions", "error"); return null; }
  if (!newer(info.latest, info.current)) { if (manual) notify(`Coffre-fort ${info.current} est à jour`); return null; }
  if (manual || autoEnabled()) {
    try {
      onProgress("Téléchargement…");
      if (await prepare(info)) {
        if (manual) notify(readyMessage());
        else systemNotify("Mise à jour prête", readyMessage());
        return info;
      }
    } catch (e) {
      console.warn("mise à jour", e);
      if (manual) notify(`Mise à jour automatique impossible (${e}) : télécharge-la depuis la page des versions`, "error");
    }
  }
  if (manual) await call("open_releases");
  else systemNotify("Mise à jour disponible", `Coffre-fort ${info.latest} est disponible : Réglages › À propos.`);
  return info;
}

// Vérification au démarrage puis toutes les 6 heures (l'app reste souvent ouverte
// dans la zone de notification).
const EVERY = 6 * 3600e3;
let timer = null;
export function dailyUpdateCheck() {
  const run = () => {
    const last = Number(localStorage.getItem("updateCheck") || 0);
    if (Date.now() - last < EVERY || pending.version) return;
    localStorage.setItem("updateCheck", String(Date.now()));
    checkForUpdate(false);
  };
  run();
  if (!timer) timer = setInterval(run, 30 * 60e3);
}
