import { lire, niveauDe, parents, siteDe } from './reglages.js';

const $ = (id) => document.getElementById(id);
const AIDES = {
  normal: 'Pubs et traqueurs connus bloqués.',
  strict: "Bloque aussi tout script, cadre ou envoi vers un autre site. Si la page casse, repasse en Normal.",
  pause: "Rien n'est bloqué sur ce site : ses pubs et traqueurs reçoivent des données.",
};
const [onglet] = await chrome.tabs.query({ active: true, currentWindow: true });
const site = siteDe(onglet?.url);
let r = await lire();

function afficher() {
  $('actif').checked = r.actif;
  $('etat').textContent = r.actif ? 'Actif' : 'Arrêté';
  document.body.classList.toggle('inactif', !r.actif);
  $('strict').checked = r.niveau === 'strict';
  for (const c of ['cookies', 'navigateur', 'suggestions']) $(c).checked = r[c];
  $('site').textContent = site ?? 'Page du navigateur';
  document.querySelector('.choix').hidden = !site;
  if (!site) { $('aide-site').textContent = "Les extensions n'ont pas accès à cette page."; return; }
  const n = niveauDe(r, site);
  document.querySelector(`input[name=site][value=${n}]`).checked = true;
  $('aide-site').textContent = AIDES[n];
}

async function changer(modifs) {
  r = { ...r, ...modifs };
  afficher();
  await chrome.storage.local.set(modifs);
  const rep = await chrome.runtime.sendMessage('appliquer');
  $('erreur').hidden = rep.ok;
  if (!rep.ok) $('erreur').textContent = `Le navigateur a refusé ce réglage : ${rep.erreur}`;
  $('recharger').hidden = !site;
}

$('actif').onchange = (e) => changer({ actif: e.target.checked });
$('strict').onchange = (e) => changer({ niveau: e.target.checked ? 'strict' : 'normal' });
for (const c of ['cookies', 'navigateur', 'suggestions']) $(c).onchange = (e) => changer({ [c]: e.target.checked });
for (const radio of document.querySelectorAll('input[name=site]')) {
  radio.onchange = () => {
    const sites = { ...r.sites };
    // On modifie la règle qui s'applique déjà, même si elle vient d'un domaine parent.
    const cle = parents(site).find((h) => Object.hasOwn(sites, h)) ?? site;
    for (const h of Object.keys(sites)) if (h.endsWith(`.${cle}`)) delete sites[h];
    if (radio.value === r.niveau) delete sites[cle];
    else sites[cle] = radio.value;
    changer({ sites });
  };
}
$('recharger').onclick = async () => { await chrome.tabs.reload(onglet.id); close(); };

afficher();
const infos = await (await fetch('regles/infos.json')).json();
const date = new Date(infos.date).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' });
$('infos').textContent = `${infos.domaines.toLocaleString('fr-FR')} domaines bloqués. Listes du ${date}.`;
