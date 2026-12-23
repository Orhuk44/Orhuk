// Remplace adsbygoogle.js : marque les emplacements comme servis, sans rien charger.
(() => {
  const marquer = () => {
    for (const ins of document.querySelectorAll('ins.adsbygoogle:not([data-adsbygoogle-status])')) {
      ins.setAttribute('data-adsbygoogle-status', 'done');
      ins.setAttribute('data-ad-status', 'filled');
    }
  };
  window.adsbygoogle = { loaded: true, length: 0, push() { marquer(); return 1; } };
  marquer();
})();
