// Relais entre les pages (content.js) et l'application de bureau.
// L'adresse utilisée est toujours celle de l'onglet vue par le navigateur,
// jamais celle annoncée par la page.
import { api } from "./api.js";

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  const url = sender.tab?.url;
  if (!url || sender.frameId !== 0) return false;
  (async () => {
    try {
      if (msg.type === "logins") {
        const { autofill = true } = await chrome.storage.local.get("autofill");
        const res = await api("/logins", { url, strict: true });
        reply({ ...res, autofill });
      } else if (msg.type === "fill") {
        reply(await api("/fill", { id: msg.id, url, strict: true }));
      } else {
        reply({ error: "inconnu" });
      }
    } catch (e) {
      reply({ error: e.message });
    }
  })();
  return true; // réponse asynchrone
});
