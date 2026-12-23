// Remplace apstag.js (Amazon) : répond « aucune enchère ».
(() => {
  const rien = (_, suite) => { if (typeof suite === 'function') setTimeout(suite, 1, []); };
  const attente = window.apstag?._Q ?? [];
  window.apstag = { init: rien, fetchBids: rien, setDisplayBids() {}, targetingKeys: () => [], _Q: [] };
  for (const [type, args] of attente) if (type === 'f') rien(...args);
})();
