// Convertit des listes au format Adblock Plus en règles declarativeNetRequest
// et en règles de masquage. Aucune dépendance.

// Priorités : la plus haute l'emporte. « neutre » et au-dessus sont utilisées
// par outils/regles-perso.mjs et extension/fond.js.
export const PRIORITE = { bloquer: 10, autoriser: 20, neutre: 25, important: 30, strict: 40, pause: 100 };

const TYPES = {
  script: 'script', image: 'image', stylesheet: 'stylesheet', css: 'stylesheet', font: 'font',
  media: 'media', object: 'object', xmlhttprequest: 'xmlhttprequest', xhr: 'xmlhttprequest',
  subdocument: 'sub_frame', frame: 'sub_frame', websocket: 'websocket', ping: 'ping',
  beacon: 'ping', other: 'other', document: 'main_frame', doc: 'main_frame',
};

// Pseudo-classes propres à uBlock/AdGuard, inconnues du CSS du navigateur.
const PROCEDURAL = /:(-abp-|has-text|contains|upward|xpath|matches-|min-text-length|watch-attr|remove|style|others|if|if-not|nth-ancestor)\b/;

// Classes que les sites utilisent comme appât : ils créent un élément qui les porte et
// regardent s'il est masqué. Elles sont traitées par contenu.js, qui épargne les appâts.
const APPAT = /^[.#](ads?|adsbox|ad-?banner|ad_banner|banner[-_]?ads?|ads?-?box|ad_box|ad-?unit|ad-?zone|ad-?space|ad-?slot|ad-?placement|ad-?placeholder|ad-?container|adsbygoogle|adsense|google-?ads?|doubleclick|sponsored|pub_300x250m?|pub_728x90|text[-_]?ads?|text-ad-links|adbadge|advert|advertisement|advertising)$/i;

/** Retire les blocs « !#if » réservés à d'autres bloqueurs (garde la branche !#else). */
export function lignes(texte) {
  const sortie = [];
  const pile = [];
  for (const brute of texte.split(/\r?\n/)) {
    const l = brute.trim();
    if (l.startsWith('!#if')) pile.push(/^!#if\s+!/.test(l));
    else if (l.startsWith('!#else')) pile.push(!pile.pop());
    else if (l.startsWith('!#endif')) pile.pop();
    else if (l && !l.startsWith('!') && !/^\[.*\]$/.test(l) && pile.every(Boolean)) sortie.push(l);
  }
  return sortie;
}

function domaines(valeur) {
  const oui = [], non = [];
  let joker = false;
  for (const d of valeur.toLowerCase().split('|')) {
    const nom = d.replace(/^~/, '');
    if (!nom) continue;
    // Un domaine « google.* » ou une expression régulière n'existe pas en DNR.
    if (!/^[a-z0-9._-]+$/.test(nom)) { joker = true; continue; }
    (d.startsWith('~') ? non : oui).push(nom);
  }
  return { oui, non, joker };
}

function filtreReseau(ligne) {
  const exception = ligne.startsWith('@@');
  let motif = exception ? ligne.slice(2) : ligne;
  let options = [];
  const regexSeule = motif.startsWith('/') && motif.endsWith('/') && motif.length > 2;
  if (!regexSeule) {
    const i = motif.lastIndexOf('$');
    if (i >= 0 && /^[a-z0-9~_-]+(=|,|$)/i.test(motif.slice(i + 1))) {
      options = motif.slice(i + 1).split(',');
      motif = motif.slice(0, i);
    }
  }
  const condition = {};
  const types = new Set(), sauf = new Set();
  let important = false, fenetre = false, masquage = null;
  for (const o of options) {
    const [nom, ...reste] = o.split('=');
    const valeur = reste.join('=');
    const negatif = nom.startsWith('~');
    const cle = nom.replace(/^~/, '').toLowerCase();
    if (TYPES[cle]) (negatif ? sauf : types).add(TYPES[cle]);
    else if (cle === 'third-party' || cle === '3p') condition.domainType = negatif ? 'firstParty' : 'thirdParty';
    else if (cle === 'first-party' || cle === '1p') condition.domainType = negatif ? 'thirdParty' : 'firstParty';
    else if (cle === 'match-case') condition.isUrlFilterCaseSensitive = true;
    else if (cle === 'important') important = true;
    else if (cle === 'popup') fenetre = true;
    else if (cle === 'all') Object.values(TYPES).forEach((t) => types.add(t));
    else if (['generichide', 'ghide', 'elemhide', 'ehide'].includes(cle)) masquage = cle[0] === 'g' ? 'generique' : 'tout';
    else if (['domain', 'from', 'to', 'denyallow'].includes(cle)) {
      const d = domaines(valeur);
      // Ignorer un « sauf » qu'on ne sait pas exprimer ferait bloquer trop large.
      if (d.joker && (!d.oui.length || d.non.length)) return null;
      if (cle === 'denyallow') condition.excludedRequestDomains = d.oui;
      else {
        const [inclus, exclus] = cle === 'to'
          ? ['requestDomains', 'excludedRequestDomains'] : ['initiatorDomains', 'excludedInitiatorDomains'];
        if (d.oui.length) condition[inclus] = d.oui;
        if (d.non.length) condition[exclus] = d.non;
      }
    } else return null; // option sans équivalent (redirect, csp, badfilter…)
  }
  if (masquage) {
    const hote = /^\|\|([a-z0-9.-]+)/i.exec(motif)?.[1];
    return hote && exception ? { masquage, hote: hote.toLowerCase().replace(/\.$/, '') } : null;
  }
  if (fenetre && !types.size) return null;

  if (types.size) condition.resourceTypes = [...types].sort();
  else if (sauf.size) condition.excludedResourceTypes = [...sauf.add('main_frame')].sort();

  if (regexSeule || (motif.startsWith('/') && motif.endsWith('/') && motif.length > 2)) {
    const source = motif.slice(1, -1);
    // RE2 ne connaît ni les assertions ni les références arrière.
    if (/\(\?[=!<]|\\[1-9]/.test(source) || /\{(\d{3,}|[3-9]\d),?\d*\}/.test(source)) return null;
    condition.regexFilter = source;
  } else {
    const hote = /^\|\|([a-z0-9.-]+\.[a-z0-9-]+)\^$/i.exec(motif)?.[1];
    if (hote && !condition.requestDomains) condition.hote = hote.toLowerCase();
    else {
      motif = motif.replace(/^\*+(?=.)/, '').replace(/(?<=.)\*+$/, '');
      if (!/^[\x21-\x7e]*$/.test(motif) || motif.startsWith('||*')) return null;
      if (motif && motif !== '*') condition.urlFilter = motif;
      else if (!condition.initiatorDomains && !condition.requestDomains) return null;
    }
  }

  let type = exception ? 'allow' : 'block';
  if (exception && types.has('main_frame')) {
    type = 'allowAllRequests';
    condition.resourceTypes = ['main_frame'];
  }
  const priority = important ? PRIORITE.important : exception ? PRIORITE.autoriser : PRIORITE.bloquer;
  return { regle: { priority, action: { type }, condition } };
}

/** Regroupe les « ||domaine^ » de mêmes options en une seule règle, puis numérote. */
function regrouper(regles) {
  const groupes = new Map(), autres = new Map();
  for (const r of regles) {
    const { hote, ...condition } = r.condition;
    const cle = JSON.stringify({ ...r, condition });
    if (hote) {
      if (!groupes.has(cle)) groupes.set(cle, { ...r, condition: { ...condition, requestDomains: new Set() } });
      groupes.get(cle).condition.requestDomains.add(hote);
    } else autres.set(cle, r);
  }
  const fusion = [...groupes.values()].map((r) => {
    const tous = r.condition.requestDomains;
    // Un sous-domaine est déjà couvert par son parent.
    const utiles = [...tous].filter((d) => {
      const p = d.split('.');
      return !p.some((_, i) => i > 0 && tous.has(p.slice(i).join('.')));
    }).sort();
    return { ...r, condition: { ...r.condition, requestDomains: utiles } };
  });
  return [...fusion, ...autres.values()].map((r, i) => ({ id: i + 1, ...r }));
}

export function convertirReseau(textes) {
  const regles = [], sansGenerique = new Set(), sansMasquage = new Set();
  let ignores = 0;
  for (const l of textes.flatMap(lignes)) {
    if (/#@?[?$%]?#/.test(l) || l.includes('##')) continue;
    const f = filtreReseau(l);
    if (!f) ignores++;
    else if (f.masquage) (f.masquage === 'tout' ? sansMasquage : sansGenerique).add(f.hote);
    else regles.push(f.regle);
  }
  return { regles: regrouper(regles), sansGenerique, sansMasquage, ignores };
}

export function convertirMasquage(textes) {
  const generiques = new Set(), appats = new Set();
  const parSite = {}, exceptions = {}, exceptes = new Set();
  const ajouter = (table, d, s) => { (table[d] ??= new Set()).add(s); };
  for (const l of textes.flatMap(lignes)) {
    const m = /^([^#]*?)#(@?)#(.+)$/.exec(l);
    if (!m) continue;
    const [, liste, arobase, selecteur] = m;
    if (/^(\+js|\^)/.test(selecteur) || PROCEDURAL.test(selecteur) || /[{}]/.test(selecteur)) continue;
    const doms = liste.toLowerCase().split(',').map((d) => d.trim()).filter(Boolean);
    const oui = doms.filter((d) => !d.startsWith('~'));
    const non = doms.filter((d) => d.startsWith('~')).map((d) => d.slice(1));
    if (arobase) {
      if (!oui.length) { exceptes.add(selecteur); exceptions['*'] ??= new Set(); exceptions['*'].add(selecteur); }
      oui.forEach((d) => { ajouter(exceptions, d, selecteur); exceptes.add(selecteur); });
      continue;
    }
    if (oui.length) oui.forEach((d) => ajouter(parSite, d, selecteur));
    else if (APPAT.test(selecteur)) appats.add(selecteur);
    else generiques.add(selecteur);
    non.forEach((d) => { ajouter(exceptions, d, selecteur); exceptes.add(selecteur); });
  }
  const liste = (table) => Object.fromEntries(Object.entries(table).map(([d, s]) => [d, [...s]]));
  return {
    // Sans exception : dans une feuille statique. Avec exception : ajoutées site par site.
    statiques: [...generiques].filter((s) => !exceptes.has(s)),
    nuancees: [...generiques].filter((s) => exceptes.has(s)),
    appats: [...appats],
    parSite: liste(parSite),
    exceptions: liste(exceptions),
  };
}
