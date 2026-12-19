// Relais entre les pages (content.js) et l'application de bureau.
// L'adresse utilisée est toujours celle de l'onglet vue par le navigateur,
// jamais celle annoncée par la page.
import { api } from "./api.js";

const store = chrome.storage.session ?? chrome.storage.local;
const key = (tabId) => `pending-${tabId}`;

// --- Clés d'accès (passkeys) -------------------------------------------------
// La page demande ; l'extension ouvre sa propre fenêtre de confirmation, qui
// renvoie le résultat directement à l'onglet (voir passkey.js).
async function passkeyRequest(msg, sender) {
  const { passkeys = true } = await chrome.storage.local.get("passkeys");
  if (!passkeys || sender.frameId !== 0 || !sender.tab?.id || !sender.url) return { fallback: true };
  const origin = new URL(sender.url).origin;
  if (!origin.startsWith("https://")) return { fallback: true };
  const o = msg.options || {};
  const rpId = msg.kind === "get" ? o.rpId : o.rp?.id;
  if (typeof rpId !== "string" || typeof o.challenge !== "string") return { fallback: true };
  let list;
  try {
    list = await api("/passkey/list", { rpId, origin, allow: msg.kind === "get" ? o.allow || [] : [] });
  } catch {
    return { fallback: true }; // application absente ou extension non appairée
  }
  if (msg.kind === "get" && !list.locked && !list.passkeys.length) return { fallback: true };
  const reqId = crypto.randomUUID();
  await store.set({ [`pk-${reqId}`]: { tabId: sender.tab.id, origin, kind: msg.kind, options: o } });
  const win = await chrome.windows.create({ url: `passkey.html?req=${reqId}`, type: "popup", width: 420, height: 480, focused: true });
  await store.set({ [`pkwin-${win.id}`]: reqId });
  return { pending: true, reqId };
}

// Fenêtre fermée sans choix : la demande est annulée.
chrome.windows.onRemoved.addListener(async (winId) => {
  const wk = `pkwin-${winId}`;
  const reqId = (await store.get(wk))[wk];
  if (!reqId) return;
  await store.remove(wk);
  const k = `pk-${reqId}`;
  const req = (await store.get(k))[k];
  if (!req) return;
  await store.remove(k);
  try {
    await chrome.tabs.sendMessage(req.tabId, { type: "passkey-result", reqId, result: { error: "Opération annulée", name: "NotAllowedError" } });
  } catch {}
});

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (msg?.type === "passkey") {
    passkeyRequest(msg, sender).then(reply, () => reply({ fallback: true }));
    return true;
  }
  const url = sender.tab?.url;
  const tabId = sender.tab?.id;
  if (!url || sender.frameId !== 0) return false;
  (async () => {
    try {
      switch (msg.type) {
        case "logins": {
          const { autofill = true, offerSave = true } = await chrome.storage.local.get(["autofill", "offerSave"]);
          const res = await api("/logins", { url, strict: true });
          return reply({ ...res, autofill, offerSave });
        }
        case "fill":
          return reply(await api("/fill", { id: msg.id, url, strict: true }));
        case "identities":
          return reply(await api("/identities"));
        case "identity":
          return reply(await api("/identity", { id: msg.id }));
        case "cards":
          if (!url.startsWith("https://")) return reply({ cards: [] });
          return reply(await api("/cards"));
        case "card":
          if (!url.startsWith("https://")) return reply({ error: "HTTPS requis" });
          return reply(await api("/card", { id: msg.id }));
        case "generate":
          return reply(await api("/generate", { length: 20 }));
        case "captured": {
          // Identifiants soumis : faut-il proposer de les enregistrer ?
          const { offerSave = true } = await chrome.storage.local.get("offerSave");
          if (!offerSave || !msg.password) return reply({});
          const r = await api("/save", { url, username: msg.username || "", password: msg.password, check: true });
          if (r.status === "new" || r.status === "update") {
            await store.set({ [key(tabId)]: { url, username: msg.username || "", password: msg.password, status: r.status, ts: Date.now() } });
          }
          return reply({ status: r.status });
        }
        case "pending": {
          const p = (await store.get(key(tabId)))[key(tabId)];
          if (!p || Date.now() - p.ts > 120000) return reply({});
          let host = "";
          try { host = new URL(p.url).hostname.replace(/^www\./, ""); } catch {}
          return reply({ host, username: p.username, status: p.status });
        }
        case "save": {
          const p = (await store.get(key(tabId)))[key(tabId)];
          await store.remove(key(tabId));
          if (!p) return reply({ error: "rien à enregistrer" });
          return reply(await api("/save", { url: p.url, username: p.username, password: p.password }));
        }
        case "dismiss":
          await store.remove(key(tabId));
          return reply({});
        default:
          return reply({ error: "inconnu" });
      }
    } catch (e) {
      reply({ error: e.message });
    }
  })();
  return true; // réponse asynchrone
});

chrome.tabs.onRemoved.addListener((tabId) => store.remove(key(tabId)));

// Clic droit dans un champ : « Générer un mot de passe ».
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({ id: "generate", title: "Coffre-fort : générer un mot de passe", contexts: ["editable"] });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "generate" || !tab?.id) return;
  try {
    const { password } = await api("/generate", { length: 20 });
    await chrome.scripting.executeScript({
      target: { tabId: tab.id, frameIds: [info.frameId ?? 0] },
      func: (pw) => {
        const el = document.activeElement;
        if (!el || el.tagName !== "INPUT") return false;
        const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
        proto.set.call(el, pw);
        el.dispatchEvent(new Event("input", { bubbles: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
        // Champ de confirmation juste après : même valeur.
        const all = [...document.querySelectorAll('input[type="password"]')];
        const next = all[all.indexOf(el) + 1];
        if (el.type === "password" && next && !next.value) {
          proto.set.call(next, pw);
          next.dispatchEvent(new Event("input", { bubbles: true }));
          next.dispatchEvent(new Event("change", { bubbles: true }));
        }
        return true;
      },
      args: [password],
    });
  } catch (e) {
    console.warn("Coffre-fort :", e.message);
  }
});
