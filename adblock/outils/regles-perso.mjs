// Règles écrites à la main, en complément des listes publiques.
import { PRIORITE } from './convertir.mjs';

const neutre = (fichier, urlFilter, plus = {}) => ({
  priority: PRIORITE.neutre,
  action: { type: 'redirect', redirect: { extensionPath: `/neutres/${fichier}` } },
  condition: { urlFilter, resourceTypes: ['script', 'xmlhttprequest'], ...plus },
});

// Scripts remplacés par une copie locale vide mais « crédible » : le site croit que
// la pub ou la mesure d'audience a chargé, et rien ne part chez Google ou Amazon.
export const neutres = [
  neutre('adsbygoogle.js', '||googlesyndication.com/pagead/js/adsbygoogle.js'),
  neutre('adsbygoogle.js', '||googlesyndication.com/pagead/show_ads.js'),
  neutre('gpt.js', '||googletagservices.com/tag/js/gpt.js'),
  neutre('gpt.js', '||doubleclick.net/tag/js/gpt.js'),
  neutre('gpt.js', '||googlesyndication.com/tag/js/gpt.js'),
  neutre('mesure.js', '||google-analytics.com/analytics.js'),
  neutre('mesure.js', '||google-analytics.com/ga.js'),
  neutre('mesure.js', '||googletagmanager.com/gtag/js'),
  neutre('mesure.js', '||googletagmanager.com/gtm.js'),
  neutre('apstag.js', '||amazon-adsystem.com/aax2/apstag.js'),
  // Détecteurs de bloqueur et fichiers appâts.
  ...['/fuckadblock.', '/blockadblock.', '/sniffadblock.', '/prebid-ads.js', '/ads-prebid.js', '/advertisement.js', '/adframe.js']
    .map((u) => neutre('appat.js', u)),
].map((r, i) => ({ id: i + 1, ...r }));

const PARAMETRES = [
  'utm_source', 'utm_medium', 'utm_campaign', 'utm_term', 'utm_content', 'utm_id', 'utm_name',
  'utm_reader', 'utm_brand', 'utm_social', 'utm_source_platform', 'utm_creative_format', 'utm_marketing_tactic',
  'gclid', 'gclsrc', 'dclid', 'gbraid', 'wbraid', 'srsltid', 'fbclid', 'igshid', 'msclkid', 'yclid',
  'ttclid', 'twclid', 'li_fat_id', 'epik', 'mc_eid', 'mkt_tok', '_hsenc', '_hsmi', 'vero_id',
  'oly_enc_id', 'oly_anon_id', '_openstat', 'wickedid',
];

// Retire des adresses les identifiants qui suivent d'un site à l'autre. Plusieurs petites
// expressions régulières plutôt qu'une grande : Chrome refuse celles de plus de 2 Ko.
const motifs = ['utm_[a-z_]+'];
const autres = PARAMETRES.filter((p) => !p.startsWith('utm_'));
for (let i = 0; i < autres.length; i += 5) motifs.push(autres.slice(i, i + 5).join('|'));

export const parametres = motifs.map((m, i) => ({
  id: i + 1,
  priority: 5,
  action: { type: 'redirect', redirect: { transform: { queryTransform: { removeParams: PARAMETRES } } } },
  condition: { regexFilter: `[?&](${m})=`, resourceTypes: ['main_frame', 'sub_frame'] },
}));
