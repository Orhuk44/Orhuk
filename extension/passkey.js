// Fenêtre de confirmation des clés d'accès : ouverte par l'extension (et non
// par la page), elle seule peut valider une création ou une connexion.
import { api } from "./api.js";

const reqId = new URLSearchParams(location.search).get("req");
const main = document.getElementById("main");
const store = chrome.storage.session ?? chrome.storage.local;
const k = `pk-${reqId}`;

const b64u = (s) => btoa(unescape(encodeURIComponent(s))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  for (const c of kids) e.append(c);
  return e;
};

async function finish(result) {
  const req = (await store.get(k))[k];
  await store.remove(k);
  if (req) {
    try { await chrome.tabs.sendMessage(req.tabId, { type: "passkey-result", reqId, result }); } catch {}
  }
  window.close();
}

function clientData(type, req) {
  return b64u(JSON.stringify({ type, challenge: req.options.challenge, origin: req.origin, crossOrigin: false }));
}

async function useKey(req, p) {
  try {
    const cd = clientData("webauthn.get", req);
    const r = await api("/passkey/get", { rpId: req.options.rpId, origin: req.origin, credentialId: p.credentialId, clientDataJSON: cd });
    if (r.locked) return render();
    await finish({ ...r, clientDataJSON: cd });
  } catch (e) {
    showError(e.message);
  }
}

async function create(req) {
  try {
    const o = req.options;
    const cd = clientData("webauthn.create", req);
    const r = await api("/passkey/create", { rpId: o.rp.id, rpName: o.rp.name, origin: req.origin, user: o.user, allow: o.exclude, clientDataJSON: cd });
    if (r.locked) return render();
    await finish({ ...r, clientDataJSON: cd });
  } catch (e) {
    showError(e.message);
  }
}

function showError(msg) {
  main.querySelector(".error")?.remove();
  main.append(el("p", { className: "error", textContent: msg }));
}

function footer() {
  return el(
    "div",
    { style: "display:flex;flex-direction:column;gap:8px;margin-top:14px" },
    el("button", { textContent: "Utiliser un autre appareil ou le navigateur", onclick: () => finish({ fallback: true }) }),
    el("button", { textContent: "Annuler", onclick: () => finish({ error: "Opération annulée", name: "NotAllowedError" }) }),
  );
}

async function render() {
  const req = (await store.get(k))[k];
  main.replaceChildren();
  if (!req) {
    main.append(el("p", { className: "muted", textContent: "Demande expirée." }));
    return;
  }
  const host = new URL(req.origin).hostname;
  let list;
  try {
    list = await api("/passkey/list", { rpId: req.kind === "get" ? req.options.rpId : req.options.rp.id, origin: req.origin, allow: req.kind === "get" ? req.options.allow : [] });
  } catch (e) {
    main.append(el("p", { className: "error", textContent: e.message }), footer());
    return;
  }
  if (list.locked) {
    main.append(
      el("p", { textContent: "Coffre-fort est verrouillé." }),
      el("p", { className: "muted", textContent: "Déverrouille l'application sur cet ordinateur, puis réessaie." }),
      el("button", { className: "primary", textContent: "Réessayer", onclick: render }),
      footer(),
    );
    return;
  }
  if (req.kind === "create") {
    const o = req.options;
    const who = o.user.name || o.user.displayName || "ce compte";
    main.append(
      el("p", {}, "Créer une clé d'accès pour ", el("b", { textContent: who }), " sur ", el("b", { textContent: host }), " ?"),
      el("p", { className: "muted", textContent: "Elle sera rangée dans ton coffre et synchronisée avec tes autres appareils. Tu pourras te connecter sans mot de passe." }),
      el("button", { className: "primary", textContent: "Enregistrer dans Coffre-fort", onclick: () => create(req) }),
      footer(),
    );
    return;
  }
  main.append(el("p", {}, "Se connecter à ", el("b", { textContent: host }), " avec :"));
  if (!list.passkeys.length) main.append(el("p", { className: "muted", textContent: "Aucune clé d'accès pour ce site dans le coffre." }));
  for (const p of list.passkeys) {
    main.append(
      el(
        "div",
        { className: "item", style: "cursor:pointer", onclick: () => useKey(req, p) },
        el("span", { textContent: "🔑" }),
        el("span", { className: "grow" }, el("b", { textContent: p.title }), el("br"), el("span", { className: "muted", textContent: p.userName || p.displayName })),
      ),
    );
  }
  main.append(footer());
}

render();
