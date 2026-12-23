// Arrière-plan : applique les réglages. Aucun appel réseau : les seuls fetch()
// lisent les fichiers de l'extension, et la politique de sécurité du manifeste
// (connect-src 'self') interdit tout le reste.
import { lire, niveauDe, parents } from './reglages.js';

const RULESETS = ['pubs', 'traqueurs', 'neutres', 'parametres'];
// Mêmes valeurs que PRIORITE dans outils/convertir.mjs.
const PRIORITE_STRICT = 40, PRIORITE_PAUSE = 100;
const TOUT = ['http://*/*', 'https://*/*'];

let donnees;
const masquage = () => (donnees ??= fetch(chrome.runtime.getURL('cosmetique/sites.json')).then((r) => r.json()));

function reglesDynamiques(r) {
  const du = (n) => Object.keys(r.sites).filter((h) => r.sites[h] === n);
  const pause = du('pause'), regles = [];
  if (pause.length) {
    regles.push({
      id: 1, priority: PRIORITE_PAUSE, action: { type: 'allowAllRequests' },
      condition: { requestDomains: pause, resourceTypes: ['main_frame'] },
    });
  }
  // Mode strict : aucun script, cadre ni envoi de données vers un autre site.
  const strict = {
    domainType: 'thirdParty',
    resourceTypes: ['script', 'sub_frame', 'xmlhttprequest', 'websocket', 'ping', 'object', 'other'],
  };
  if (r.niveau === 'strict') {
    const relaches = [...du('normal'), ...pause];
    if (relaches.length) strict.excludedInitiatorDomains = relaches;
  } else strict.initiatorDomains = du('strict');
  if (r.niveau === 'strict' || strict.initiatorDomains.length) {
    regles.push({ id: 2, priority: PRIORITE_STRICT, action: { type: 'block' }, condition: strict });
  }
  return regles;
}

async function scripts(r) {
  const anciens = await chrome.scripting.getRegisteredContentScripts();
  if (anciens.length) await chrome.scripting.unregisterContentScripts();
  if (!r.actif) return;
  const { sansGenerique, sansMasquage } = await masquage();
  const motifs = (hotes) => hotes.map((h) => (/^[\d.]+$/.test(h) ? `*://${h}/*` : `*://*.${h}/*`));
  const pause = Object.keys(r.sites).filter((h) => r.sites[h] === 'pause');
  const commun = { matches: TOUT, allFrames: true, runAt: 'document_start', persistAcrossSessions: true };
  await chrome.scripting.registerContentScripts([
    { ...commun, id: 'generique', css: ['cosmetique/generique.css'], excludeMatches: motifs([...pause, ...sansGenerique, ...sansMasquage]) },
    { ...commun, id: 'contenu', js: ['contenu.js'], excludeMatches: motifs([...pause, ...sansMasquage]) },
    { ...commun, id: 'discretion', js: ['discretion.js'], world: 'MAIN', excludeMatches: motifs(pause) },
    {
      ...commun, id: 'youtube', js: ['youtube.js'], world: 'MAIN', excludeMatches: motifs(pause),
      matches: ['*://*.youtube.com/*', '*://*.youtube-nocookie.com/*'],
    },
  ]);
}

async function vieprivee(r) {
  const { network, services, websites } = chrome.privacy;
  const regler = async (reglage, actif, value) => {
    if (!reglage) return; // absent de ce navigateur
    try {
      if (actif) await reglage.set({ value });
      else await reglage.clear({});
    } catch (e) { console.warn('Réglage refusé par le navigateur :', e.message); }
  };
  const nav = r.actif && r.navigateur;
  await Promise.all([
    regler(websites.thirdPartyCookiesAllowed, r.actif && r.cookies, false),
    regler(services.searchSuggestEnabled, r.actif && r.suggestions, false),
    regler(network.networkPredictionEnabled, nav, false),
    regler(network.webRTCIPHandlingPolicy, nav, 'default_public_interface_only'),
    regler(services.alternateErrorPagesEnabled, nav, false),
    regler(services.spellingServiceEnabled, nav, false),
    regler(services.safeBrowsingExtendedReportingEnabled, nav, false),
    regler(websites.hyperlinkAuditingEnabled, nav, false),
    regler(websites.topicsEnabled, nav, false),
    regler(websites.fledgeEnabled, nav, false),
    regler(websites.adMeasurementEnabled, nav, false),
    regler(websites.relatedWebsiteSetsEnabled, nav, false),
  ]);
}

async function appliquer() {
  const r = await lire();
  const dnr = chrome.declarativeNetRequest;
  await dnr.updateEnabledRulesets(r.actif ? { enableRulesetIds: RULESETS } : { disableRulesetIds: RULESETS });
  const anciennes = await dnr.getDynamicRules();
  await dnr.updateDynamicRules({
    removeRuleIds: anciennes.map((x) => x.id),
    addRules: r.actif ? reglesDynamiques(r) : [],
  });
  await dnr.setExtensionActionOptions({ displayActionCountAsBadgeText: r.actif });
  await chrome.action.setBadgeBackgroundColor({ color: '#2f6f4f' });
  await scripts(r);
  await vieprivee(r);
}

// Une application à la fois, dans l'ordre des demandes.
let file = Promise.resolve();
const demander = () => {
  const suite = file.then(appliquer);
  file = suite.catch((e) => console.error('Réglages non appliqués :', e));
  return suite;
};
chrome.runtime.onInstalled.addListener(demander);
chrome.runtime.onStartup.addListener(demander);

/** Sélecteurs propres à un hôte, y compris les règles « google.* ». */
function pour(table, hote) {
  const cles = parents(hote);
  const jokers = cles.flatMap((h) => {
    const p = h.split('.');
    return p.slice(1).map((_, i) => `${p.slice(0, i + 1).join('.')}.*`);
  });
  return [...cles, ...jokers].flatMap((c) => (Object.hasOwn(table, c) ? table[c] : []));
}

async function masquer(expediteur) {
  const { tab, frameId, url, origin } = expediteur;
  const adresse = /^https?:/.test(url ?? '') ? url : origin;
  if (!tab || !/^https?:/.test(adresse ?? '')) return [];
  const hote = new URL(adresse).hostname;
  const r = await lire();
  // Un cadre suit le réglage de la page qui le contient.
  const page = /^https?:/.test(tab.url ?? '') ? new URL(tab.url).hostname : hote;
  if (!r.actif || niveauDe(r, page) === 'pause') return [];
  const d = await masquage();
  const sauf = new Set([...pour(d.exceptions, hote), ...(d.exceptions['*'] ?? [])]);
  const sansGenerique = parents(hote).some((h) => d.sansGenerique.includes(h));
  const garder = (s) => !sauf.has(s);
  const selecteurs = [...pour(d.parSite, hote), ...(sansGenerique ? [] : d.nuancees)].filter(garder);
  if (selecteurs.length) {
    await chrome.scripting.insertCSS({
      target: { tabId: tab.id, frameIds: [frameId] },
      origin: 'USER', // invisible pour la page
      css: [...new Set(selecteurs)].map((s) => `${s}{display:none!important}`).join('\n'),
    });
  }
  return sansGenerique ? [] : d.appats.filter(garder);
}

chrome.runtime.onMessage.addListener((message, expediteur, repondre) => {
  if (expediteur.id !== chrome.runtime.id) return false;
  if (message === 'masquer') {
    masquer(expediteur).then(repondre, () => repondre([])); // cadre déjà fermé
    return true;
  }
  if (message === 'appliquer' && expediteur.url?.startsWith(chrome.runtime.getURL(''))) {
    demander().then(() => repondre({ ok: true }), (e) => repondre({ ok: false, erreur: e.message }));
    return true;
  }
  return false;
});
