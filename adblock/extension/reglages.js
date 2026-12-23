// Réglages, gardés uniquement sur cet ordinateur (storage.local, jamais synchronisés).
export const DEFAUT = {
  actif: true,
  niveau: 'normal',        // niveau par défaut : 'normal' ou 'strict'
  sites: {},               // hôte → 'normal' | 'strict' | 'pause'
  cookies: true,           // bloquer les cookies tiers
  navigateur: true,        // couper les envois annexes du navigateur
  suggestions: true,       // couper l'envoi de la frappe au moteur de recherche
};

export async function lire() {
  return { ...DEFAUT, ...(await chrome.storage.local.get(DEFAUT)) };
}

/** Site d'une adresse, ou null si l'extension ne peut pas y agir. */
export function siteDe(url) {
  try {
    const u = new URL(url);
    return /^https?:$/.test(u.protocol) ? u.hostname.replace(/^www\./, '') : null;
  } catch { return null; }
}

/** « a.b.c » → ['a.b.c', 'b.c', 'c'] */
export function parents(hote) {
  const p = hote.split('.');
  return p.map((_, i) => p.slice(i).join('.'));
}

export function niveauDe(reglages, hote) {
  for (const h of parents(hote)) if (Object.hasOwn(reglages.sites, h)) return reglages.sites[h];
  return reglages.niveau;
}
