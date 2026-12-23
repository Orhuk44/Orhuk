// S'exécute dans la page, avant ses scripts. Neutralise les détecteurs de bloqueur
// les plus répandus (FuckAdBlock, BlockAdBlock, SniffAdBlock) : ils répondent
// toujours « pas de bloqueur ».
(() => {
  class Detecteur {
    setOption() { return this; }
    check() { return true; }
    clearEvent() {}
    emitEvent() { return this; }
    onDetected() { return this; }
    onNotDetected(suite) { if (typeof suite === 'function') setTimeout(suite, 1); return this; }
    on(detecte, suite) { return detecte ? this : this.onNotDetected(suite); }
  }
  const instance = new Detecteur();
  const poser = (nom, valeur) => {
    try {
      Object.defineProperty(window, nom, { get: () => valeur, set() {}, enumerable: false, configurable: false });
    } catch { /* déjà défini par la page */ }
  };
  for (const nom of ['FuckAdBlock', 'BlockAdBlock', 'SniffAdBlock']) {
    poser(nom, Detecteur);
    poser(nom[0].toLowerCase() + nom.slice(1), instance);
  }
})();
