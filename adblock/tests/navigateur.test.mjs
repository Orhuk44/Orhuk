// Charge l'extension dans un vrai Chromium, face à un faux Internet local qui note
// chaque requête reçue. Demande Playwright et openssl.
//   node --test adblock/tests/navigateur.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:https';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, beforeEach, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const EXT = fileURLToPath(new URL('../extension', import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), 'adblock-'));
let serveur, nav, fond, page, recu = [];

const PAGES = {
  'journal.fr/': `<h1>Article</h1>
    <img src="https://images-ok.net/photo.png">
    <script src="https://cdn-ok.net/lib.js"></script>
    <script src="https://securepubads.g.doubleclick.net/pagead/x.js"></script>
    <script src="https://static.criteo.net/js/ld/publishertag.js"></script>
    <script src="https://connect.facebook.net/en_US/fbevents.js"></script>
    <script src="https://www.google-analytics.com/analytics.js"></script>
    <script>navigator.sendBeacon('https://api.mixpanel.com/track','x')</script>
    <div class="ad-unit" id="vraie-pub" style="width:300px;height:250px"><b>PUB</b></div>
    <div class="ad-unit" id="appat" style="position:absolute;left:-9999px;width:300px;height:250px"><b>x</b></div>
    <div class="pub_300x250 pub_300x250m pub_728x90 text-ad textAd text_ad text_ads text-ads text-ad-links" id="appat2" style="width:1px;height:1px;position:absolute;left:-10000px"></div>
    <div class="AdSenseHeader GENERIQUE" id="generique">pub</div>`,
  'detecteur.fr/': `<div id="mur" hidden>Désactivez votre bloqueur</div>
    <ins class="adsbygoogle" style="display:block;width:300px;height:250px"></ins>
    <script>window.mur = (m) => { document.title = 'MUR ' + m; };</script>
    <script src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js" onerror="mur('script')"></script>
    <script src="/js/prebid-ads.js"></script>
    <script>
      if (!window.canRunAds) mur('appât');
      if (!window.adsbygoogle?.loaded) mur('adsbygoogle');
      if (typeof fuckAdBlock === 'undefined') mur('fab');
      else fuckAdBlock.onDetected(() => mur('fab')).onNotDetected(() => { window.fabOk = true; });
      window.reponse = fetch('https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js', { mode: 'no-cors' })
        .then(() => 'ok', () => { mur('fetch'); return 'bloqué'; });
      window.reponseCors = fetch('https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js').then(() => 'ok', () => 'bloqué');
    </script>`,
  'www.youtube.com/': `<script>var ytInitialPlayerResponse = {adPlacements:[1], adSlots:[1], videoDetails:{title:'t'}};
    window.lu = JSON.parse('{"playerAds":[1],"streamingData":{}}');</script>`,
};

const reglages = (r) => fond.evaluate(async (x) => {
  await chrome.storage.local.clear();
  await chrome.storage.local.set(x);
}, r).then(async () => {
  const p = await nav.newPage();
  await p.goto(`chrome-extension://${new URL(fond.url()).host}/popup.html`);
  const rep = await p.evaluate(() => chrome.runtime.sendMessage('appliquer'));
  await p.close();
  assert.deepEqual(rep, { ok: true });
});
const vers = (hote) => recu.filter((r) => r.startsWith(hote));
const visible = (id) => page.locator(`#${id}`).evaluate((e) => getComputedStyle(e).display !== 'none');

before(async () => {
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2', '-subj', '/CN=test',
    '-keyout', join(tmp, 'k.pem'), '-out', join(tmp, 'c.pem')], { stdio: 'ignore' });
  serveur = createServer({ key: readFileSync(join(tmp, 'k.pem')), cert: readFileSync(join(tmp, 'c.pem')) }, (q, s) => {
    const adresse = q.headers.host + q.url;
    recu.push(adresse);
    const html = PAGES[adresse.split('?')[0]];
    s.writeHead(200, { 'content-type': html ? 'text/html; charset=utf-8' : 'text/javascript', 'access-control-allow-origin': '*' });
    s.end(html ? `<!doctype html>${html}` : '');
  });
  await new Promise((r) => serveur.listen(0, '127.0.0.1', r));
  nav = await chromium.launchPersistentContext(join(tmp, 'profil'), {
    channel: 'chromium', headless: true,
    args: [`--disable-extensions-except=${EXT}`, `--load-extension=${EXT}`, '--no-proxy-server', '--ignore-certificate-errors',
      `--host-resolver-rules=MAP * 127.0.0.1:${serveur.address().port}`],
  });
  fond = nav.serviceWorkers()[0] ?? await nav.waitForEvent('serviceworker');
  await fond.evaluate(async () => {
    while ((await chrome.scripting.getRegisteredContentScripts()).length < 4) await new Promise((r) => setTimeout(r, 50));
  });
});
after(async () => { await nav?.close(); serveur?.close(); rmSync(tmp, { recursive: true, force: true }); });
beforeEach(async () => { await page?.close(); page = await nav.newPage(); recu = []; });

test('bloque pubs et traqueurs, laisse passer le reste', async () => {
  await page.goto('https://journal.fr/');
  await page.waitForTimeout(1800);
  assert.deepEqual([...new Set(recu.map((r) => r.split('/')[0]))].filter((h) => !h.includes('google') || h.includes('analytics') || h.includes('doubleclick')).sort(),
    ['cdn-ok.net', 'images-ok.net', 'journal.fr']);
  assert.equal(await visible('vraie-pub'), false);
  assert.equal(await visible('appat'), true, 'un appât masqué trahit le bloqueur');
  assert.equal(await visible('appat2'), true, 'un appât masqué trahit le bloqueur');
});

test('la feuille générique et le masquage par site sont appliqués', async () => {
  const [selecteur] = readFileSync(join(EXT, 'cosmetique/generique.css'), 'utf8').match(/^\.[\w-]+(?=\{)/m);
  const { parSite } = JSON.parse(readFileSync(join(EXT, 'cosmetique/sites.json'), 'utf8'));
  const [site, [propre]] = Object.entries(parSite).find(([d, s]) => /^[a-z]+\.fr$/.test(d) && /^\.[\w-]+$/.test(s[0]));
  PAGES[`${site}/`] = `<p id="g" class="${selecteur.slice(1)}">x</p><p id="s" class="${propre.slice(1)}">x</p><p id="n">x</p>`;
  await page.goto(`https://${site}/`);
  await page.waitForTimeout(300);
  assert.deepEqual([await visible('g'), await visible('s'), await visible('n')], [false, false, true]);
});

test('les détecteurs de bloqueur ne voient rien', async () => {
  await page.goto('https://detecteur.fr/');
  await page.waitForTimeout(1800);
  assert.equal(await page.title(), '');
  assert.equal(await page.evaluate(() => window.fabOk), true);
  assert.equal(await page.evaluate(() => window.reponse), 'ok');
  assert.equal(await page.evaluate(() => window.reponseCors), 'ok');
  assert.deepEqual(vers('pagead2'), [], 'le vrai script de Google a été demandé');
  // La page ne peut pas reconnaître l'extension par une adresse fixe.
  const id = new URL(fond.url()).host;
  assert.equal(await page.evaluate((i) => fetch(`chrome-extension://${i}/neutres/gpt.js`).then(() => true, () => false), id), false);
});

test('retire les identifiants de suivi des adresses', async () => {
  await page.goto('https://journal.fr/?id=7&utm_source=x&fbclid=abc');
  assert.equal(page.url(), 'https://journal.fr/?id=7');
  await page.goto('https://journal.fr/?id=8&wickedid=1');
  assert.equal(page.url(), 'https://journal.fr/?id=8');
  assert.deepEqual(vers('journal.fr/?').filter((u) => /utm_|fbclid|wickedid/.test(u)), []);
});

test('YouTube : annonces retirées des réponses du lecteur', async () => {
  await page.goto('https://www.youtube.com/');
  assert.deepEqual(await page.evaluate(() => [window.ytInitialPlayerResponse, window.lu]),
    [{ videoDetails: { title: 't' } }, { streamingData: {} }]);
});

test('mode strict : aucun script tiers ; pause : tout passe', async () => {
  await reglages({ sites: { 'journal.fr': 'strict' } });
  await page.goto('https://journal.fr/');
  await page.waitForTimeout(300);
  assert.deepEqual(vers('cdn-ok.net'), []);
  assert.equal(vers('images-ok.net').length, 1);

  await reglages({ sites: { 'journal.fr': 'pause' } });
  recu = [];
  await page.goto('https://journal.fr/');
  await page.waitForTimeout(1800);
  assert.equal(vers('static.criteo.net').length, 1);
  assert.equal(await visible('vraie-pub'), true);

  await reglages({ niveau: 'strict', sites: { 'detecteur.fr': 'normal' } });
  recu = [];
  await page.goto('https://journal.fr/');
  assert.deepEqual(vers('cdn-ok.net'), []);

  await reglages({ actif: false });
  recu = [];
  await page.goto('https://journal.fr/');
  assert.equal(vers('static.criteo.net').length, 1);
  await reglages({});
});

test("l'extension ne peut contacter aucun serveur", async () => {
  const essai = () => fetch('https://fuite.example/x').then(() => 'parti', () => 'refusé');
  assert.equal(await fond.evaluate(essai), 'refusé');
  await page.goto(`chrome-extension://${new URL(fond.url()).host}/popup.html`);
  assert.equal(await page.evaluate(essai), 'refusé');
  assert.deepEqual(vers('fuite'), []);
});

test('les envois annexes du navigateur sont coupés', async () => {
  const lire = () => fond.evaluate(async () => {
    const { network: n, services: s, websites: w } = chrome.privacy;
    const v = async (x) => (x ? (await x.get({})).value : false);
    return Promise.all([n.networkPredictionEnabled, s.searchSuggestEnabled, s.spellingServiceEnabled, s.alternateErrorPagesEnabled,
      w.thirdPartyCookiesAllowed, w.hyperlinkAuditingEnabled, w.topicsEnabled, w.fledgeEnabled, w.adMeasurementEnabled].map(v));
  });
  assert.deepEqual(await lire(), Array(9).fill(false));
  await reglages({ cookies: false });
  assert.equal((await lire())[4], true);
  await reglages({});
});

test('expressions régulières : les nôtres passent, Chrome n’écarte que quelques-unes des listes', async () => {
  const refus = (f) => fond.evaluate(async (l) => {
    const res = await Promise.all(l.map((regex) => chrome.declarativeNetRequest.isRegexSupported({ regex })));
    return l.filter((_, i) => !res[i].isSupported);
  }, JSON.parse(readFileSync(join(EXT, `regles/${f}.json`), 'utf8')).map((r) => r.condition.regexFilter).filter(Boolean));
  assert.deepEqual(await refus('parametres'), []);
  // Trop lourdes pour Chrome (2 Ko), il les ignore au chargement.
  assert.ok((await refus('pubs')).length + (await refus('traqueurs')).length < 20);
});
