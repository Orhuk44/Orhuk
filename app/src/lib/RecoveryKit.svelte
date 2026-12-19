<script>
  import { loc } from "./i18n.js";
  // Kit d'urgence : affiche la clé de récupération et permet de l'imprimer.
  let { code, onClose } = $props();
  const date = new Date().toLocaleDateString(loc(), { dateStyle: "long" });
</script>

<div class="modal-bg" role="presentation">
  <div class="modal card">
    <div class="kit" id="kit">
      <h2>🛡️ Kit d'urgence Coffre-fort</h2>
      <p>Créé le {date}. Conserve cette page imprimée en lieu sûr (pas sur l'ordinateur).</p>
      <p>Si tu oublies ton mot de passe maître : écran de déverrouillage → « Mot de passe oublié ? » → saisis cette clé.</p>
      <div class="code">{code}</div>
      <p class="small">Quiconque possède cette clé ET une copie de ton coffre peut l'ouvrir. Une nouvelle clé annule la précédente.</p>
      <p class="small">Mot de passe maître (facultatif, à la main) : ______________________________</p>
    </div>
    <div class="row noprint" style="margin-top:14px">
      <button class="primary" onclick={() => window.print()}>🖨️ Imprimer</button>
      <button onclick={onClose}>J'ai noté la clé</button>
    </div>
  </div>
</div>

<style>
  .modal-bg { position: fixed; inset: 0; background: #000b; display: grid; place-items: center; z-index: 60; padding: 16px; }
  .modal { width: min(560px, 100%); }
  .code { font-family: "Cascadia Mono", Consolas, monospace; font-size: 22px; letter-spacing: .08em; text-align: center; padding: 18px; border: 2px dashed var(--accent); border-radius: 10px; margin: 16px 0; user-select: text; word-break: break-all; }
  .small { font-size: 12px; color: var(--muted); }
  p { line-height: 1.5; }
  @media print {
    :global(body *) { visibility: hidden; }
    .kit, :global(.kit *) { visibility: visible; color: #000 !important; }
    .kit { position: absolute; left: 0; top: 0; width: 100%; padding: 30px; }
    .noprint { display: none; }
  }
</style>
