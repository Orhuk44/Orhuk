<script>
  import { save } from "@tauri-apps/plugin-dialog";
  import { call, copyText, notify } from "../api.svelte.js";

  let { entry, onClose } = $props();
  let includeNotes = $state(false);
  let includeTotp = $state(false);
  let includeFields = $state(true);
  let expires = $state(24);
  let passphrase = $state("");
  let busy = $state(false);

  function safeName(t) {
    return (t || "partage").replace(/[^\p{L}\p{N} _-]/gu, "").trim().slice(0, 40) || "partage";
  }

  async function create() {
    const path = await save({ defaultPath: `${safeName(entry.title)} - partage.html`, filters: [{ name: "Page HTML chiffrée", extensions: ["html"] }] });
    if (!path) return;
    busy = true;
    try {
      const r = await call("share_entry", {
        id: entry.id,
        options: { include_notes: includeNotes, include_totp: includeTotp, include_fields: includeFields, expires_hours: Number(expires) },
        path,
      });
      passphrase = r.passphrase;
    } catch (e) { notify(e, "error"); }
    busy = false;
  }
</script>

<div class="modal-bg" role="presentation" onclick={onClose}>
  <div class="modal card" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && onClose()}>
    <h3>Partager « {entry.title} »</h3>
    {#if !passphrase}
      <p class="muted small">Crée un fichier chiffré à envoyer (e-mail, clé USB, messagerie). Le destinataire l'ouvre dans son navigateur avec une phrase secrète, que vous lui donnez par un autre moyen (SMS, appel). Rien ne passe par un serveur.</p>
      <label class="check"><input type="checkbox" bind:checked={includeFields} /> Champs personnalisés</label>
      <label class="check"><input type="checkbox" bind:checked={includeNotes} /> Notes</label>
      {#if entry.totp}<label class="check"><input type="checkbox" bind:checked={includeTotp} /> Secret 2FA (le destinataire pourra générer les codes)</label>{/if}
      <label for="share-exp">Validité affichée</label>
        <select id="share-exp" bind:value={expires}>
          <option value={1}>1 heure</option><option value={24}>24 heures</option><option value={168}>7 jours</option><option value={0}>Sans limite</option>
        </select>
      <div class="row" style="justify-content:flex-end;margin-top:14px">
        <button class="ghost" onclick={onClose}>Annuler</button>
        <button class="primary" disabled={busy} onclick={create}>{busy ? "Chiffrement…" : "Créer le fichier"}</button>
      </div>
    {:else}
      <p>Fichier créé. Phrase secrète à transmettre <b>séparément</b> :</p>
      <div class="row"><span class="grow mono" style="font-size:16px">{passphrase}</span><button class="icon" onclick={() => copyText(passphrase, "Phrase copiée")}>Copier</button></div>
      <p class="muted small">Elle n'est pas conservée : notez-la maintenant. Une fois le fichier envoyé, toute personne qui a le fichier et la phrase peut le lire ; la validité est un rappel pour le destinataire, elle ne peut pas être imposée hors ligne.</p>
      <div class="row" style="justify-content:flex-end"><button class="primary" onclick={onClose}>Terminé</button></div>
    {/if}
  </div>
</div>

<style>
  .check { display: flex; gap: 8px; align-items: center; margin: 6px 0; }
  .check input { width: auto; }
</style>
