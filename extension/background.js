// Relais entre les pages (content.js) et l'application de bureau.
// L'adresse utilisée est toujours celle de l'onglet vue par le navigateur,
// jamais celle annoncée par la page.
import { api } from "./api.js";

const store = chrome.storage.session ?? chrome.storage.local;
const key = (tabId) => `pending-${tabId}`;
const fkey = (tabId) => `filled-${tabId}`;

const hostOf = (url) => { try { return new URL(url).hostname.replace(/^www\./, "").toLowerCase(); } catch { return ""; } };
// Même site au sens large : accounts.google.com et google.com, login.live.com et live.com…
const siteOf = (host) => host.split(".").slice(-2).join(".");
const sameSite = (a, b) => !!a && !!b && siteOf(a) === siteOf(b);

// Sites où l'utilisateur ne veut plus de propositions.
async function neverList() {
  const { neverSites = [] } = await chrome.storage.local.get("neverSites");
  return neverSites;
}
async function isNever(url) {
  const h = hostOf(url);
  return (await neverList()).some((n) => h === n || h.endsWith("." + n));
}

// Dernier compte rempli dans l'onglet : sert aux formulaires en plusieurs
// étapes (identifiant puis mot de passe) et aux changements de mot de passe.
async function remembered(tabId, url, maxAge = 5 * 60000) {
  const r = (await store.get(fkey(tabId)))[fkey(tabId)];
  if (!r || Date.now() - r.ts > maxAge || !sameSite(r.host, hostOf(url))) return null;
  return r;
}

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
  if (!url) return false;
  // Formulaire dans un cadre (iFrame) : l'app vérifie qu'il est du même site que la page.
  const frame = sender.frameId ? sender.url : undefined;
  const call = (path, body = {}) => api(path, frame ? { ...body, url, frame } : body);
  (async () => {
    try {
      switch (msg.type) {
        case "logins": {
          const { autofill = true, offerSave = true } = await chrome.storage.local.get(["autofill", "offerSave"]);
          if (await isNever(url)) return reply({ never: true, logins: [] });
          const res = await call("/logins", { url, strict: true });
          return reply({ ...res, autofill, offerSave });
        }
        case "alias":
          return reply(await call("/alias", { url }));
        case "unlock":
          return reply(await call("/show"));
        case "status":
          return reply(await call("/status"));
        case "never": {
          const h = hostOf(url);
          const list = await neverList();
          if (h && !list.includes(h)) await chrome.storage.local.set({ neverSites: [...list, h] });
          await store.remove(key(tabId));
          return reply({ ok: true, host: h });
        }
        case "remember": {
          // Le contenu ne peut retenir qu'un compte réellement proposé pour ce site.
          await store.set({ [fkey(tabId)]: { id: msg.id, username: msg.username || "", host: hostOf(url), ts: Date.now() } });
          return reply({});
        }
        case "continue": {
          // Étape « mot de passe » d'un formulaire en plusieurs pages.
          if (await isNever(url)) return reply({});
          const r = await remembered(tabId, url, 3 * 60000);
          if (!r || r.stepDone) return reply({});
          await store.set({ [fkey(tabId)]: { ...r, stepDone: true } });
          return reply({ id: r.id });
        }
        case "fill":
          return reply(await call("/fill", { id: msg.id, url, strict: true }));
        case "identities":
          return reply(await call("/identities"));
        case "identity":
          return reply(await call("/identity", { id: msg.id }));
        case "cards":
          if (!url.startsWith("https://")) return reply({ cards: [] });
          return reply(await call("/cards"));
        case "card":
          if (!url.startsWith("https://")) return reply({ error: "HTTPS requis" });
          return reply(await call("/card", { id: msg.id }));
        case "generate": {
          // Règles du site : attribut de la page, sinon liste publique d'Apple.
          const rules = msg.rules || (await siteRules(url)) || undefined;
          return reply(await call("/generate", { length: 20, url, remember: true, rules, minlength: msg.minlength || undefined, maxlength: msg.maxlength || undefined }));
        }
        case "copyTotp": {
          const { copyTotp = true } = await chrome.storage.local.get("copyTotp");
          if (!copyTotp) return reply({});
          return reply(await call("/copy-totp", { id: msg.id, url, strict: true }));
        }
        case "captured": {
          // Identifiants soumis : faut-il proposer de les enregistrer ?
          const { offerSave = true } = await chrome.storage.local.get("offerSave");
          if (!offerSave || !msg.password || (await isNever(url))) return reply({});
          // Changement de mot de passe : on vise le compte rempli juste avant.
          const rem = await remembered(tabId, url, 30 * 60000);
          const username = msg.username || (msg.change ? rem?.username : "") || "";
          const id = msg.change || !msg.username || msg.username === rem?.username ? rem?.id : undefined;
          const r = await call("/save", { url, username, password: msg.password, check: true, id });
          if (r.status === "new" || r.status === "update") {
            await store.set({ [key(tabId)]: { url, username, password: msg.password, status: r.status, id, ts: Date.now() } });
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
          const r = await call("/save", { url: p.url, username: p.username, password: p.password, id: p.id });
          if (p.id && r.status === "updated") await store.remove(fkey(tabId));
          return reply(r);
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

chrome.tabs.onRemoved.addListener((tabId) => store.remove([key(tabId), fkey(tabId)]));

// Règles de mot de passe connues (longueur maximale, caractères refusés…) :
// liste publique « password-manager-resources » d'Apple, mise en cache 7 jours.
const RULES_URL = "https://raw.githubusercontent.com/apple/password-manager-resources/main/quirks/password-rules.json";
async function siteRules(url) {
  let host = "";
  try { host = new URL(url).hostname.replace(/^www\./, ""); } catch { return null; }
  let { quirks, quirksAt = 0 } = await chrome.storage.local.get(["quirks", "quirksAt"]);
  if (!quirks || Date.now() - quirksAt > 7 * 86400000) {
    try {
      const r = await fetch(RULES_URL);
      if (r.ok) {
        quirks = Object.fromEntries(Object.entries(await r.json()).map(([d, v]) => [d, v["password-rules"]]).filter(([, v]) => v));
        await chrome.storage.local.set({ quirks, quirksAt: Date.now() });
      }
    } catch {}
  }
  if (!quirks) return null;
  // Domaine exact, puis domaines parents (compte.exemple.fr → exemple.fr).
  const parts = host.split(".");
  for (let i = 0; i < parts.length - 1; i++) {
    const d = parts.slice(i).join(".");
    if (quirks[d]) return quirks[d];
  }
  return null;
}

// Fenêtres d'authentification HTTP (« Basic Auth ») : remplies avec le compte
// du site s'il n'y en a qu'un. Un seul essai par requête pour ne pas boucler.
const authTried = new Set();
async function authFor(details) {
  if (details.isProxy || authTried.has(details.requestId)) return {};
  authTried.add(details.requestId);
  setTimeout(() => authTried.delete(details.requestId), 60000);
  try {
    const { autofill = true } = await chrome.storage.local.get("autofill");
    if (!autofill || (await isNever(details.url))) return {};
    const r = await api("/logins", { url: details.url, strict: true });
    if (r.locked || r.logins?.length !== 1) return {};
    const c = await api("/fill", { id: r.logins[0].id, url: details.url, strict: true });
    return c.password ? { authCredentials: { username: c.username || "", password: c.password } } : {};
  } catch {
    return {};
  }
}
try {
  chrome.webRequest?.onAuthRequired.addListener((details, callback) => {
    authFor(details).then(callback);
  }, { urls: ["<all_urls>"] }, ["asyncBlocking"]);
} catch {
  // Firefox : réponse par promesse.
  try { chrome.webRequest?.onAuthRequired.addListener((d) => authFor(d), { urls: ["<all_urls>"] }, ["blocking"]); } catch {}
}

// Suggestions intégrées du navigateur (mots de passe, adresses, cartes) :
// coupées tant que l'option est active, pour que seul le menu Coffre-fort
// s'affiche sous les champs. Rétablies si l'option est décochée.
const BROWSER_SUGGESTIONS = ["passwordSavingEnabled", "autofillAddressEnabled", "autofillCreditCardEnabled"];
async function applyBrowserSuggestions() {
  const svc = chrome.privacy?.services;
  if (!svc) return;
  const { replaceBrowser = true } = await chrome.storage.local.get("replaceBrowser");
  for (const k of BROWSER_SUGGESTIONS) {
    if (!svc[k]) continue;
    try {
      if (replaceBrowser) await svc[k].set({ value: false });
      else await svc[k].clear({});
    } catch (e) {
      console.warn("Coffre-fort :", k, e?.message || e);
    }
  }
}
chrome.runtime.onInstalled.addListener(applyBrowserSuggestions);
chrome.runtime.onStartup.addListener(applyBrowserSuggestions);
chrome.storage.onChanged.addListener((c, area) => {
  if (area === "local" && "replaceBrowser" in c) applyBrowserSuggestions();
});

// Clic droit dans un champ : « Générer un mot de passe ».
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({ id: "generate", title: "Coffre-fort : générer un mot de passe", contexts: ["editable"] });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "generate" || !tab?.id) return;
  try {
    const { password } = await api("/generate", { length: 20, url: tab.url, remember: true, rules: (await siteRules(tab.url)) || undefined });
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
