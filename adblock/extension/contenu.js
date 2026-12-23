// Demande le masquage propre au site, puis masque les emplacements aux noms très
// courants (« .ad-unit »…) sauf s'ils ressemblent à un appât posé par le site pour
// savoir si un bloqueur est là : minuscule, vide ou placé hors de l'écran.
chrome.runtime.sendMessage('masquer').then((appats) => {
  if (!appats?.length) return;
  const selecteur = appats.join(',');
  const estAppat = (el) => {
    const b = el.getBoundingClientRect(), s = getComputedStyle(el);
    return b.width < 50 || b.height < 20 || b.right + scrollX <= 0 || b.bottom + scrollY <= 0
      || s.visibility === 'hidden' || Number(s.opacity) < 0.1 || !el.childElementCount;
  };
  const passer = () => {
    for (const el of document.querySelectorAll(selecteur)) {
      if (!estAppat(el)) el.style.setProperty('display', 'none', 'important');
    }
  };
  const lancer = () => { passer(); setTimeout(passer, 1500); setTimeout(passer, 5000); };
  if (document.readyState === 'complete') lancer();
  else addEventListener('load', lancer, { once: true });
}).catch(() => {});
