// Relais entre les pages (content.js) et l'application de bureau.
// L'adresse utilisée est toujours celle de l'onglet vue par le navigateur,
// jamais celle annoncée par la page.
import { api } from "./api.js";

const store = chrome.storage.session ?? chrome.storage.local;
const key = (tabId) => `pending-${tabId}`;

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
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
