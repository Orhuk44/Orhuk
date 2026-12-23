// Remplace Google Analytics et Tag Manager. Certains sites attendent leur réponse
// avant de suivre un lien ou d'envoyer un formulaire : on la donne tout de suite.
(() => {
  const suite = (o) => {
    if (!o || typeof o !== 'object') return;
    for (const c of ['hitCallback', 'eventCallback', 'event_callback']) {
      if (typeof o[c] === 'function') setTimeout(o[c], 1);
    }
  };
  const examiner = (args) => { for (const a of args) suite(a); };
  const suivi = new Proxy({}, { get: (_, c) => (c === 'then' || typeof c === 'symbol' ? undefined : () => undefined) });

  const nomGa = window.GoogleAnalyticsObject || 'ga';
  const file = window[nomGa]?.q ?? [];
  const ga = (...args) => {
    examiner(args);
    const f = args.at(-1);
    if (typeof f === 'function') setTimeout(() => f(suivi), 1);
  };
  Object.assign(ga, { create: () => suivi, getByName: () => suivi, getAll: () => [suivi], remove() {}, loaded: true });
  window[nomGa] = ga;
  for (const args of file) ga(...args);

  const couche = (window.dataLayer ??= []);
  if (Array.isArray(couche)) {
    const examinerEntree = (e) => (typeof e?.length === 'number' ? examiner(Array.from(e)) : suite(e));
    couche.forEach(examinerEntree);
    couche.push = function (...entrees) {
      entrees.forEach(examinerEntree);
      return Array.prototype.push.apply(this, entrees);
    };
  }
})();
