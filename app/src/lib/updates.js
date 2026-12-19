// Recherche de mise à jour : intégrée pour la version installée sur Windows,
// sinon (Android, exe portable) on propose la page de téléchargement.
import { call, notify, systemNotify } from "../api.svelte.js";

function newer(a, b) {
  const pa = a.split(".").map(Number), pb = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) > (pb[i] || 0);
  return false;
}

export async function checkForUpdate(manual = false, onProgress = () => {}) {
  let info;
  try { info = await call("update_info"); } catch (e) { if (manual) notify(e, "error"); return null; }
  if (!info.latest) { if (manual) notify("Impossible de joindre GitHub pour vérifier les versions", "error"); return null; }
  if (!newer(info.latest, info.current)) { if (manual) notify(`Coffre-fort ${info.current} est à jour`); return null; }
  if (info.installer) {
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const up = await check();
      if (up) {
        if (!manual) {
          systemNotify("Mise à jour disponible", `Coffre-fort ${up.version} est disponible : Réglages › À propos pour l'installer.`);
          return info;
        }
        onProgress("Téléchargement…");
        await up.downloadAndInstall();
        const { relaunch } = await import("@tauri-apps/plugin-process");
        await relaunch();
        return info;
      }
    } catch (e) {
      if (manual) notify(`Mise à jour intégrée impossible (${e}) : télécharge-la depuis la page des versions`, "error");
    }
  }
  if (manual) await call("open_releases");
  else systemNotify("Mise à jour disponible", `Coffre-fort ${info.latest} est disponible : Réglages › À propos.`);
  return info;
}

// Une vérification automatique par jour au plus.
export function dailyUpdateCheck() {
  const last = Number(localStorage.getItem("updateCheck") || 0);
  if (Date.now() - last < 864e5) return;
  localStorage.setItem("updateCheck", String(Date.now()));
  checkForUpdate(false);
}
