// Remplace gpt.js (Google Publisher Tag) : même interface, aucune annonce.
(() => {
  const chaine = (plus = {}) => {
    const moi = new Proxy(plus, {
      get: (o, c) => (c in o || typeof c === 'symbol' || c === 'then' ? o[c] : () => moi),
    });
    return moi;
  };
  const emplacement = (chemin = '', _taille, id = '') => chaine({
    getAdUnitPath: () => chemin, getSlotElementId: () => id, getTargeting: () => [], getTargetingKeys: () => [],
    getResponseInformation: () => null, getAttributeKeys: () => [], getSizes: () => [], getHtml: () => '',
  });
  const listes = { getSlots: () => [], getTargeting: () => [], getTargetingKeys: () => [], getAttributeKeys: () => [], isInitialLoadDisabled: () => false, getVersion: () => '1' };
  const pubads = chaine(listes);
  const attente = window.googletag?.cmd ?? [];
  const executer = (...fs) => {
    for (const f of fs) try { if (typeof f === 'function') f(); } catch (e) { console.error(e); }
    return 1;
  };
  window.googletag = Object.assign(window.googletag ?? {}, {
    apiReady: true, pubadsReady: true, cmd: { push: executer, length: 0 },
    pubads: () => pubads, companionAds: () => chaine(), content: () => chaine(),
    defineSlot: emplacement, defineOutOfPageSlot: (c, id) => emplacement(c, null, id),
    sizeMapping: () => chaine({ build: () => [] }),
    enableServices() {}, display() {}, destroySlots: () => true, openConsole() {}, disablePublisherConsole() {},
    setAdIframeTitle() {}, setConfig() {}, getConfig: () => ({}), getVersion: () => '1',
    enums: { OutOfPageFormat: {}, TrafficSource: {} },
  });
  executer(...attente);
})();
