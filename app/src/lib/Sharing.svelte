<script>
  // 3.0 : code de partage personnel, membres du coffre partagé, accès d'urgence
  // avec délai (GitHub Actions) et ouverture d'un accès d'urgence reçu.
  import { ask, loc } from "./i18n.js";
  import { call, notify, copyText } from "../api.svelte.js";
  let { onChanged = () => {} } = $props();

  let me = $state(null);
  let st = $state(null);
  let requests = $state([]);
  const refresh = async () => {
    try { st = await call("sharing_status"); } catch { st = null; }
    try { requests = await call("delayed_requests"); } catch { requests = []; }
  };
  refresh();

  async function showMe() {
    try { me = await call("identity_info"); } catch (e) { notify(e, "error"); }
  }

  // Ajout d'un membre : on montre l'empreinte avant de confirmer.
  let mName = $state(""), mCode = $state(""), mFp = $state("");
  async function checkMember() {
    try { mFp = await call("identity_fingerprint", { code: mCode }); } catch (e) { mFp = ""; notify(e, "error"); }
  }
  async function addMember() {
    try {
      await call("member_add", { name: mName, code: mCode });
      notify(`${mName} peut maintenant ouvrir ce coffre avec sa propre clé`);
      mName = ""; mCode = ""; mFp = ""; refresh();
    } catch (e) { notify(e, "error"); }
  }
  let removing = $state(null), rmPass = $state("");
  async function removeMember(m) {
    try {
      await call("member_remove", { fingerprint: m.fingerprint, password: rmPass || null });
      notify(`${m.name} retiré : la clé du coffre a été changée. Pense à lui retirer aussi l'accès au dépôt GitHub.`);
      removing = null; rmPass = ""; refresh();
    } catch (e) { notify(e, "error"); }
  }

  // Accès d'urgence avec délai.
  let dName = $state(""), dLogin = $state(""), dCode = $state(""), dDays = $state(7), dBusy = $state(false), inviteUrl = $state("");
  async function addDelayed() {
    dBusy = true;
    try {
      inviteUrl = await call("delayed_add", { name: dName, login: dLogin, code: dCode, days: Number(dDays) });
      notify("Accès d'urgence avec délai prêt");
      dName = ""; dCode = ""; refresh();
    } catch (e) { notify(e, "error"); }
    dBusy = false;
  }
  async function removeDelayed(d) {
    if (!(await ask(`Retirer l'accès d'urgence de ${d.name} ?`, { title: "Accès d'urgence", kind: "warning", okLabel: "Retirer", cancelLabel: "Annuler" }))) return;
    try { await call("delayed_remove", { fingerprint: d.fingerprint }); refresh(); } catch (e) { notify(e, "error"); }
  }

  // Rejoindre un coffre partagé (membre).
  let jRepo = $state(""), jPath = $state("coffre.cfv"), jToken = $state(""), jName = $state(""), jBusy = $state(false);
  async function join() {
    jBusy = true;
    try {
      await call("shared_join", { repo: jRepo, path: jPath, token: jToken, name: jName });
      notify("Coffre partagé ajouté et ouvert avec ta clé");
      jToken = ""; onChanged();
    } catch (e) { notify(e, "error"); }
    jBusy = false;
  }

  // Côté proche : ouvrir un accès reçu.
  let rFile = $state(""), rText = $state(""), rName = $state(""), rPass = $state(""), rPass2 = $state(""), rBusy = $state(false);
  async function pickVaultFile(e) {
    const f = e.target.files?.[0];
    if (f) rFile = await f.text();
  }
  async function openReceived() {
    if (rPass !== rPass2) { notify("Les deux mots de passe ne correspondent pas", "error"); return; }
    rBusy = true;
    try {
      await call("delayed_open", { content: rFile, released: rText, name: rName, newPassword: rPass });
      notify("Coffre ouvert et enregistré sur cet appareil");
      onChanged();
    } catch (e) { notify(e, "error"); }
    rBusy = false;
  }
</script>

<section class="card" id="r-partage">
  <h3>Mon code de partage</h3>
  <p class="muted">Donne ce code aux personnes qui veulent partager un coffre avec toi ou te confier un accès d'urgence. Il ne contient aucun secret. Il utilise une clé classique (X25519) et une clé résistante aux ordinateurs quantiques (ML-KEM-768) : il faudrait casser les deux. Range-le de préférence dans ton coffre personnel.</p>
  {#if me}
    <p>Empreinte à comparer de vive voix : <b class="mono">{me.fingerprint}</b></p>
    <div class="row"><span class="mono grow small" style="word-break:break-all;max-height:4.5em;overflow:auto">{me.code}</span><button onclick={() => copyText(me.code, "Code copié")}>Copier</button></div>
  {:else}
    <button onclick={showMe}>Afficher mon code de partage</button>
  {/if}

  {#if requests.length}
    {#each requests as r}
      <p class="warn">⚠️ {r.login} a demandé un accès d'urgence le {new Date(r.created).toLocaleDateString(loc())}. Pour refuser, ferme la demande : <a href={r.url} target="_blank" rel="noreferrer">voir la demande</a>.</p>
    {/each}
  {/if}

  {#if st}
    <h3 style="margin-top:20px">Membres de ce coffre</h3>
    <p class="muted">Chaque membre ouvre ce coffre avec sa propre clé (son code de partage), sans connaître le mot de passe. Pour la synchro, donne-lui aussi accès au dépôt GitHub du coffre. Les membres choisissent ce coffre dans la liste des coffres pendant que leur coffre personnel est ouvert.</p>
    {#each st.members as m (m.fingerprint)}
      <div class="row" style="justify-content:space-between;margin:6px 0">
        <span>👤 {m.name} <span class="muted mono small">{m.fingerprint}</span></span>
        {#if removing === m.fingerprint}
          <span class="row">
            {#if st.has_password}<input type="password" placeholder="Mot de passe du coffre" bind:value={rmPass} />{/if}
            <button class="danger" onclick={() => removeMember(m)}>Confirmer</button>
            <button class="ghost" onclick={() => (removing = null)}>Annuler</button>
          </span>
        {:else}
          <button class="danger" onclick={() => (removing = m.fingerprint)}>Retirer</button>
        {/if}
      </div>
    {/each}
    {#if removing}<p class="muted small">Retirer un membre change la clé du coffre : la clé de récupération, les parts d'urgence et les déverrouillages rapides de cet appareil seront à refaire, et tes autres appareils te redemanderont le mot de passe.</p>{/if}
    <details>
      <summary>Ajouter un membre</summary>
      <input placeholder="Nom (ex. Camille)" bind:value={mName} />
      <textarea rows="3" placeholder="Code de partage (CF1-…)" bind:value={mCode} oninput={() => (mFp = "")}></textarea>
      {#if mFp}
        <p>Empreinte : <b class="mono">{mFp}</b>. Vérifie avec la personne qu'elle voit la même dans son application.</p>
        <button class="primary" disabled={!mName.trim()} onclick={addMember}>C'est la même, ajouter</button>
      {:else}
        <button disabled={!mCode.trim()} onclick={checkMember}>Vérifier le code</button>
      {/if}
    </details>

    <h3 style="margin-top:20px">Accès d'urgence avec délai</h3>
    <p class="muted">Un proche pourra ouvrir ce coffre si tu ne réponds plus : il ouvre une demande sur le dépôt GitHub de synchro ; si tu ne la fermes pas avant le délai, GitHub lui remet automatiquement un texte que seule son application peut utiliser. Il faut la synchro GitHub active, et un jeton de synchro avec les droits Secrets, Workflows (lecture/écriture) et Issues (lecture). Tu es prévenu ici et par e-mail par GitHub à chaque demande.</p>
    {#each st.delayed as d (d.fingerprint)}
      <div class="row" style="justify-content:space-between;margin:6px 0">
        <span>⏳ {d.name} (@{d.login}, {d.days} j) <span class="muted mono small">{d.fingerprint}</span></span>
        <button class="danger" onclick={() => removeDelayed(d)}>Retirer</button>
      </div>
    {/each}
    {#if inviteUrl}
      <p>Dernière étape : <a href={inviteUrl} target="_blank" rel="noreferrer">invite son compte GitHub sur le dépôt</a> avec le rôle <b>Read</b> (lecture seule, surtout pas Write). Dis-lui ensuite d'ouvrir une demande intitulée « Demande d'accès d'urgence » le jour où il en a besoin.</p>
    {/if}
    <details>
      <summary>Ajouter un proche</summary>
      <input placeholder="Nom du proche" bind:value={dName} />
      <input placeholder="Son compte GitHub (ex. camille-dupont)" bind:value={dLogin} />
      <textarea rows="3" placeholder="Son code de partage (CF1-…)" bind:value={dCode}></textarea>
      <label for="d-days">Délai sans réponse avant l'accès</label>
      <select id="d-days" bind:value={dDays}><option value={2}>2 jours</option><option value={7}>7 jours</option><option value={14}>14 jours</option><option value={30}>30 jours</option></select>
      <button class="primary" style="margin-top:8px" disabled={dBusy || !dName.trim() || !dLogin.trim() || !dCode.trim()} onclick={addDelayed}>{dBusy ? "Configuration de GitHub…" : "Créer l'accès"}</button>
    </details>
  {/if}

  <h3 style="margin-top:20px">Rejoindre un coffre partagé</h3>
  <details>
    <summary>On m'a ajouté comme membre</summary>
    <p class="muted small">Ton coffre personnel doit être ouvert. Le propriétaire t'a ajouté avec ton code de partage et t'a donné accès à son dépôt GitHub ; crée un jeton GitHub limité à ce dépôt (Contents : lecture/écriture).</p>
    <input placeholder="Dépôt (propriétaire/nom)" bind:value={jRepo} />
    <input placeholder="Fichier (coffre.cfv)" bind:value={jPath} />
    <input type="password" placeholder="Jeton GitHub" bind:value={jToken} />
    <input placeholder="Nom du coffre (ex. Famille)" bind:value={jName} />
    <button class="primary" style="margin-top:8px" disabled={jBusy || !jRepo.trim() || !jToken.trim()} onclick={join}>{jBusy ? "Téléchargement…" : "Rejoindre"}</button>
  </details>

  <h3 style="margin-top:20px">Accès d'urgence reçu</h3>
  <details>
    <summary>J'ai reçu un texte de déblocage</summary>
    <p class="muted small">Ton coffre personnel doit être ouvert (c'est lui qui contient ta clé). Télécharge le fichier du coffre (.cfv) depuis le dépôt GitHub, colle le texte publié dans la demande, puis choisis un mot de passe pour garder ce coffre sur cet appareil.</p>
    <input type="file" accept=".cfv,application/json" onchange={pickVaultFile} />
    <textarea rows="3" placeholder="Texte de déblocage" bind:value={rText}></textarea>
    <input placeholder="Nom du coffre (ex. Coffre de Papa)" bind:value={rName} />
    <input type="password" placeholder="Nouveau mot de passe (10 caractères ou plus)" bind:value={rPass} />
    <input type="password" placeholder="Confirmer le mot de passe" bind:value={rPass2} />
    <button class="primary" style="margin-top:8px" disabled={rBusy || !rFile || !rText.trim() || rPass.length < 10} onclick={openReceived}>{rBusy ? "Ouverture…" : "Ouvrir le coffre"}</button>
  </details>
</section>

<style>
  textarea { width: 100%; box-sizing: border-box; margin-top: 6px; font-family: var(--mono, monospace); font-size: 12px; }
  input { margin-top: 6px; }
  .warn { color: var(--warn, #f2cc60); }
  details { margin-top: 8px; }
</style>
