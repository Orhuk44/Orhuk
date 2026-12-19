<script>
  import { loc } from "./i18n.js";
  // Accès d'urgence : une page par proche, avec sa part du secret.
  let { shares, holders, threshold, onClose } = $props();
  const date = new Date().toLocaleDateString(loc(), { dateStyle: "long" });
  let shown = $state(0);
  const all = $derived(shares.map((s, i) => ({ share: s, holder: holders[i] || `Proche ${i + 1}` })));
</script>

<div class="modal-bg" role="presentation">
  <div class="modal card">
    <div class="row noprint" style="flex-wrap:wrap;margin-bottom:10px">
      {#each all as p, i}
        <button class:primary={shown === i} onclick={() => (shown = i)}>{p.holder}</button>
      {/each}
    </div>
    {#each all as p, i}
      <div class="kit" class:hidden={shown !== i}>
        <h2>🛡️ Accès d'urgence Coffre-fort</h2>
        <p>Pour <b>{p.holder}</b>, créé le {date}.</p>
        <p>Cette part ne permet rien seule. Avec <b>{threshold}</b> parts sur {all.length} (détenues par {holders.join(", ")}), il est possible d'ouvrir le coffre si son propriétaire ne le peut plus.</p>
        <div class="code">{p.share}</div>
        <p class="small">Le moment venu : installer Coffre-fort, ouvrir une copie du coffre (« Depuis une sauvegarde » ou la synchronisation GitHub), puis sur l'écran de déverrouillage « Mot de passe oublié ? » et saisir les {threshold} parts, une par ligne.</p>
        <p class="small">À garder en lieu sûr, sur papier. Un nouveau partage annule celui-ci.</p>
      </div>
    {/each}
    <div class="row noprint" style="margin-top:14px">
      <button class="primary" onclick={() => window.print()}>🖨️ Imprimer la page de {all[shown].holder}</button>
      <button onclick={onClose}>Terminé</button>
    </div>
  </div>
</div>

<style>
  .modal-bg { position: fixed; inset: 0; background: #000b; display: grid; place-items: center; z-index: 60; padding: 16px; }
  .modal { width: min(600px, 100%); max-height: 95vh; overflow: auto; }
  .hidden { display: none; }
  .code { font-family: "Cascadia Mono", Consolas, monospace; font-size: 17px; letter-spacing: .05em; text-align: center; padding: 16px; border: 2px dashed var(--accent); border-radius: 10px; margin: 16px 0; user-select: text; word-break: break-all; }
  .small { font-size: 12px; color: var(--muted); }
  p { line-height: 1.5; }
  @media print {
    :global(body *) { visibility: hidden; }
    .kit:not(.hidden), :global(.kit:not(.hidden) *) { visibility: visible; color: #000 !important; }
    .kit { position: absolute; left: 0; top: 0; width: 100%; padding: 30px; }
    .noprint { display: none; }
  }
</style>
