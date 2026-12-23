// Télécharge les listes publiques et régénère les règles embarquées.
//   node adblock/outils/mettre-a-jour.mjs [dossier-de-listes-locales]
// C'est la seule étape qui utilise Internet, et elle est lancée à la main :
// l'extension, elle, ne télécharge jamais rien.
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { convertirMasquage, convertirReseau } from './convertir.mjs';
import { neutres, parametres } from './regles-perso.mjs';

const G = 'https://raw.githubusercontent.com/';
const LISTES = {
  easylist: G + 'uBlockOrigin/uAssetsCDN/main/thirdparties/easylist.txt',
  easyprivacy: G + 'uBlockOrigin/uAssetsCDN/main/thirdparties/easyprivacy.txt',
  liste_fr: G + 'easylist/listefr/master/liste_fr.txt',
  antiadblock_en: G + 'easylist/antiadblockfilters/master/antiadblockfilters/antiadblock_english.txt',
  antiadblock_fr: G + 'easylist/antiadblockfilters/master/antiadblockfilters/antiadblock_french.txt',
};
// Une liste nettement plus courte que d'habitude est sans doute tronquée.
const MINIMUM = { easylist: 40000, easyprivacy: 30000, liste_fr: 5000, antiadblock_en: 1000, antiadblock_fr: 100 };
// Minimum de règles statiques que Chrome garantit à chaque extension.
const LIMITE_REGLES = 30000, LIMITE_REGEX = 1000;

const local = process.argv[2];
const textes = {};
for (const [nom, url] of Object.entries(LISTES)) {
  if (local) textes[nom] = await readFile(join(local, `${nom}.txt`), 'utf8');
  else {
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${nom} : HTTP ${r.status}`);
    textes[nom] = await r.text();
  }
  const n = textes[nom].split('\n').length;
  if (n < MINIMUM[nom]) throw new Error(`${nom} : seulement ${n} lignes, liste sans doute incomplète`);
}

const { easylist, easyprivacy, liste_fr, antiadblock_en, antiadblock_fr } = textes;
const pubs = convertirReseau([easylist, liste_fr, antiadblock_en, antiadblock_fr]);
const traqueurs = convertirReseau([easyprivacy]);
const masquage = convertirMasquage([easylist, easyprivacy, liste_fr, antiadblock_en, antiadblock_fr]);

const toutes = [...pubs.regles, ...traqueurs.regles, ...neutres, ...parametres];
const regex = toutes.filter((r) => r.condition.regexFilter).length;
if (toutes.length > LIMITE_REGLES) throw new Error(`${toutes.length} règles : au-delà des ${LIMITE_REGLES} garanties`);
if (regex > LIMITE_REGEX) throw new Error(`${regex} expressions régulières : trop`);

const ext = fileURLToPath(new URL('../extension/', import.meta.url));
const ecrire = (f, regles) => writeFile(join(ext, f), '[\n' + regles.map((r) => JSON.stringify(r)).join(',\n') + '\n]\n');
await ecrire('regles/pubs.json', pubs.regles);
await ecrire('regles/traqueurs.json', traqueurs.regles);
await ecrire('regles/neutres.json', neutres);
await ecrire('regles/parametres.json', parametres);
// Une règle CSS par sélecteur : un sélecteur invalide n'annule que lui-même.
await writeFile(join(ext, 'cosmetique/generique.css'),
  masquage.statiques.map((s) => `${s}{display:none!important}`).join('\n') + '\n');
await writeFile(join(ext, 'cosmetique/sites.json'), JSON.stringify({
  nuancees: masquage.nuancees,
  appats: masquage.appats,
  sansGenerique: [...pubs.sansGenerique, ...traqueurs.sansGenerique].sort(),
  sansMasquage: [...pubs.sansMasquage, ...traqueurs.sansMasquage].sort(),
  exceptions: masquage.exceptions,
  parSite: masquage.parSite,
}, null, 0).replaceAll('],"', '],\n"') + '\n');
const domaines = new Set(toutes.filter((r) => r.action.type === 'block').flatMap((r) => r.condition.requestDomains ?? [])).size;
await writeFile(join(ext, 'regles/infos.json'), JSON.stringify({
  date: new Date().toISOString().slice(0, 10), regles: toutes.length, domaines,
}) + '\n');

console.log(`Réseau : ${toutes.length} règles (${pubs.regles.length} pubs, ${traqueurs.regles.length} traqueurs), ${domaines} domaines, ${regex} regex`);
console.log(`Masquage : ${masquage.statiques.length} génériques, ${masquage.nuancees.length} nuancées, ${masquage.appats.length} appâts, ${Object.keys(masquage.parSite).length} sites`);
console.log(`Filtres sans équivalent dans le navigateur : ${pubs.ignores + traqueurs.ignores}`);
