// Expérimental : retire les annonces des réponses du lecteur YouTube avant qu'il les
// lise. YouTube change souvent ; si une vidéo ne se lance plus, mettre le site en pause.
(() => {
  const CLES = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const nettoyer = (o) => {
    if (!o || typeof o !== 'object') return o;
    for (const cible of [o, o.playerResponse, ...(Array.isArray(o) ? o.map((x) => x?.playerResponse) : [])]) {
      if (cible && typeof cible === 'object') for (const c of CLES) if (c in cible) delete cible[c];
    }
    return o;
  };
  const lireJson = JSON.parse;
  JSON.parse = new Proxy(lireJson, { apply: (f, moi, args) => nettoyer(Reflect.apply(f, moi, args)) });
  Response.prototype.json = new Proxy(Response.prototype.json, {
    apply: (f, moi, args) => Reflect.apply(f, moi, args).then(nettoyer),
  });
  let initiale;
  Object.defineProperty(window, 'ytInitialPlayerResponse', {
    get: () => initiale, set: (v) => { initiale = nettoyer(v); }, configurable: true,
  });
})();
