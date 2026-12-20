<script>
  import { save } from "./i18n.js";
  import { call, copyText, notify } from "../api.svelte.js";

  let { entry, onClose } = $props();
  let includeNotes = $state(false);
  let includeTotp = $state(false);
  let includeFields = $state(true);
  let expires = $state(24);
  let passphrase = $state("");
  let busy = $state(false);
  // Lien (page de lecture en ligne, clé dans le lien) ou fichier HTML chiffré.
  let mode = $state("link");
  let withPass = $state(false);
  let link = $state("");
  let done = $state(false);
  const opts = () => ({ include_notes: includeNotes, include_totp: includeTotp, include_fields: includeFields, expires_hours: Number(expires) });

  async function createLink() {
    busy = true;
    try {
      const r = await call("share_link", { id: entry.id, options: opts(), withPassphrase: withPass });
      link = r.url; passphrase = r.passphrase || ""; done = true;
    } catch (e) { notify(e, "error"); }
    busy = false;
  }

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
        options: opts(),
        path,
      });
      passphrase = r.passphrase; done = true;
    } catch (e) { notify(e, "error"); }
    busy = false;
  }
</script>

<div class="modal-bg" role="presentation" onclick={onClose}>
  <div class="modal card" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && onClose()}>
    <h3>Partager « {entry.title} »</h3>
    {#if !done}
      <div class="row" role="radiogroup" aria-label="Type de partage">
        <label class="check"><input type="radio" bind:group={mode} value="link" /> Lien</label>
        <label class="check"><input type="radio" bind:group={mode} value="file" /> Fichier chiffré</label>
      </div>
      {#if mode === "link"}
        <p class="muted small">Crée un lien à envoyer. Le contenu est chiffré dans le lien lui-même (après le #) : la page de lecture ne reçoit jamais ni le contenu ni la clé. Après la date de validité, la page refuse de l'afficher.</p>
        <label class="check"><input type="checkbox" bind:checked={withPass} /> Exiger aussi une phrase secrète (à donner par un autre moyen)</label>
      {:else}
        <p class="muted small">Crée un fichier chiffré à envoyer (e-mail, clé USB, messagerie). Le destinataire l'ouvre dans son navigateur avec une phrase secrète, que vous lui donnez par un autre moyen (SMS, appel). Rien ne passe par un serveur.</p>
      {/if}
      <label class="check"><input type="checkbox" bind:checked={includeFields} /> Champs personnalisés</label>
      <label class="check"><input type="checkbox" bind:checked={includeNotes} /> Notes</label>
      {#if entry.totp}<label class="check"><input type="checkbox" bind:checked={includeTotp} /> Secret 2FA (le destinataire pourra générer les codes)</label>{/if}
      <label for="share-exp">Validité affichée</label>
        <select id="share-exp" bind:value={expires}>
          <option value={1}>1 heure</option><option value={24}>24 heures</option><option value={168}>7 jours</option><option value={0}>Sans limite</option>
        </select>
      <div class="row" style="justify-content:flex-end;margin-top:14px">
        <button class="ghost" onclick={onClose}>Annuler</button>
        {#if mode === "link"}
          <button class="primary" disabled={busy} onclick={createLink}>{busy ? "Chiffrement…" : "Créer le lien"}</button>
        {:else}
          <button class="primary" disabled={busy} onclick={create}>{busy ? "Chiffrement…" : "Créer le fichier"}</button>
        {/if}
      </div>
    {:else if link}
      <p>Lien créé :</p>
      <div class="row"><span class="grow mono" style="font-size:12px;word-break:break-all;max-height:5em;overflow:auto">{link}</span><button class="icon" onclick={() => copyText(link, "Lien copié")}>Copier</button></div>
      {#if passphrase}
        <p>Phrase secrète à transmettre <b>séparément</b> :</p>
        <div class="row"><span class="grow mono" style="font-size:16px">{passphrase}</span><button class="icon" onclick={() => copyText(passphrase, "Phrase copiée")}>Copier</button></div>
      {/if}
      <p class="muted small">Rien n'est conservé : copiez-le maintenant. Toute personne qui a le lien{passphrase ? " et la phrase" : ""} peut lire le contenu jusqu'à la date de validité ; une personne qui l'a déjà ouvert a pu le copier.</p>
      <div class="row" style="justify-content:flex-end"><button class="primary" onclick={onClose}>Terminé</button></div>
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
