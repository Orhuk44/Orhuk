import { tr, lang } from "./lib/i18n.js";
import { invoke } from "@tauri-apps/api/core";
import { explain } from "./lib/errors.js";

/** Appel d'une commande Rust ; les erreurs arrivent sous forme de texte. */
export const call = (cmd, args = {}) => invoke(cmd, args);

export const toast = $state({ text: "", hint: "", kind: "info", id: 0 });

export function notify(text, kind = "info") {
  if (kind === "error") {
    invoke("diag_log", { message: String(text) }).catch(() => {});
    const x = explain(text);
    toast.text = x.text;
    toast.hint = x.hint;
  } else {
    toast.text = String(text);
    toast.hint = "";
  }
  toast.kind = kind;
  const id = ++toast.id;
  setTimeout(() => {
    if (toast.id === id) toast.text = "";
  }, kind === "error" ? 7000 : 3500);
}

/** Dernière copie : affichée avec un compte à rebours jusqu'à l'effacement. */
export const clip = $state({ label: "", secs: 0, until: 0, id: 0 });

function copied(label, secs) {
  clip.label = label;
  clip.secs = secs;
  clip.until = secs ? Date.now() + secs * 1000 : Date.now() + 2500;
  clip.id++;
}

export async function clearClipboard() {
  try { await call("clipboard_clear"); } catch {}
  clip.until = 0;
  clip.label = "";
}

export async function copy(id, field, label) {
  try {
    const secs = await call("copy_field", { id, field });
    copied(`${label} copié`, secs);
    return true;
  } catch (e) {
    notify(e, "error");
    return false;
  }
}

export async function copyText(text, label = "Copié") {
  try {
    const secs = await call("copy_text", { text });
    copied(label, secs);
    return true;
  } catch (e) {
    notify(e, "error");
    return false;
  }
}

export const strengthLabel = {
  veryweak: "Très faible",
  weak: "Faible",
  fair: "Moyen",
  strong: "Fort",
  verystrong: "Très fort",
};

/** Scanne un QR code avec la caméra (Android) ; renvoie le texte ou null. */
export async function scanQr() {
  const { scan, Format, requestPermissions, checkPermissions } = await import("@tauri-apps/plugin-barcode-scanner");
  let perm = await checkPermissions();
  if (perm !== "granted") perm = await requestPermissions();
  if (perm !== "granted") throw "Autorise l'accès à la caméra pour scanner";
  const r = await scan({ windowed: false, formats: [Format.QRCode] });
  return r?.content ?? null;
}

/** Lit un QR code dans un fichier image choisi par l'utilisateur. */
export async function qrFromFile(file) {
  const buf = new Uint8Array(await file.arrayBuffer());
  let bin = "";
  for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
  return call("decode_qr_image", { dataBase64: btoa(bin) });
}

// Notification système (si autorisée), sinon simple message dans l'app.
export async function systemNotify(title, body) {
  title = tr(title);
  body = tr(body);
  try {
    const n = await import("@tauri-apps/plugin-notification");
    let ok = await n.isPermissionGranted();
    if (!ok) ok = (await n.requestPermission()) === "granted";
    if (ok) { n.sendNotification({ title, body }); return; }
  } catch {}
  notify(`${title}${lang() === "en" ? ":" : " :"} ${body}`);
}
