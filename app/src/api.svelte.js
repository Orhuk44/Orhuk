import { invoke } from "@tauri-apps/api/core";

/** Appel d'une commande Rust ; les erreurs arrivent sous forme de texte. */
export const call = (cmd, args = {}) => invoke(cmd, args);

export const toast = $state({ text: "", kind: "info", id: 0 });

export function notify(text, kind = "info") {
  toast.text = String(text);
  toast.kind = kind;
  const id = ++toast.id;
  setTimeout(() => {
    if (toast.id === id) toast.text = "";
  }, 3500);
}

export async function copy(id, field, label) {
  try {
    const secs = await call("copy_field", { id, field });
    notify(`${label} copié${secs ? ` (effacé dans ${secs} s)` : ""}`);
  } catch (e) {
    notify(e, "error");
  }
}

export async function copyText(text, label = "Copié") {
  try {
    const secs = await call("copy_text", { text });
    notify(`${label}${secs ? ` (effacé dans ${secs} s)` : ""}`);
  } catch (e) {
    notify(e, "error");
  }
}

export const strengthLabel = {
  veryweak: "Très faible",
  weak: "Faible",
  fair: "Moyen",
  strong: "Fort",
  verystrong: "Très fort",
};
