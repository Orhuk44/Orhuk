// node --test adblock/tests/convertir.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { convertirMasquage, convertirReseau, lignes } from '../outils/convertir.mjs';

const une = (l) => convertirReseau([l]).regles[0];

test('regroupe les domaines et retire les sous-domaines déjà couverts', () => {
  const { regles } = convertirReseau(['||pub.com^\n||a.pub.com^\n||autre.net^\n||tiers.org^$third-party']);
  assert.equal(regles.length, 2);
  assert.deepEqual(regles[0].condition.requestDomains, ['autre.net', 'pub.com']);
  assert.equal(regles[1].condition.domainType, 'thirdParty');
});

test('une exception l’emporte sur un blocage, « important » sur une exception', () => {
  const p = (l) => une(l).priority;
  assert.ok(p('||a.com^') < p('@@||a.com^'));
  assert.ok(p('@@||a.com^') < p('||a.com^$important'));
});

test('exclure un type ne fait jamais bloquer la page elle-même', () => {
  assert.deepEqual(une('/pub/$~image').condition.excludedResourceTypes, ['image', 'main_frame']);
});

test('ignore ce qui ne peut pas être exprimé sans bloquer trop large', () => {
  for (const l of ['||a.com^$popup', '||a.com^$domain=google.*', '||a.com^$csp=x', '/a(?!b)/', '||a.com^$domain=~google.*|b.com|~c.b.com']) {
    assert.equal(convertirReseau([l]).regles.length, 0, l);
  }
});

test('blocs conditionnels', () => {
  assert.deepEqual(lignes('a\n!#if ext_ublock\nb\n!#else\nc\n!#endif\n! note\nd'), ['a', 'c', 'd']);
});

test('masquage : génériques, appâts, sites et exceptions', () => {
  const m = convertirMasquage(['##.bloc-pub\n##.ad-unit\n##.x\nsite.fr#@#.x\na.fr,b.fr##.y\n##.z:has-text(a)\nc.fr##+js(x)']);
  assert.deepEqual(m.statiques, ['.bloc-pub']);
  assert.deepEqual(m.appats, ['.ad-unit']);
  assert.deepEqual(m.nuancees, ['.x']);
  assert.deepEqual(m.parSite, { 'a.fr': ['.y'], 'b.fr': ['.y'] });
  assert.deepEqual(m.exceptions, { 'site.fr': ['.x'] });
});
