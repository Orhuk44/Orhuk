<script>
  // Assistant de premier lancement : importer, sécuriser, synchroniser,
  // installer l'extension (ou activer le remplissage sur Android).
  import { onMount } from "svelte";
  import { call, notify, copyText } from "../api.svelte.js";
  import { trap } from "./a11y.js";
  import { enable as enableAutostart } from "@tauri-apps/plugin-autostart";
  let { onGo, onClose, onChanged } = $props();

  let desktop = $state(true);
  let step = $state(0);
  let bridge = $state(null);
  let bio = $state(null);
  let imported = $state(null);
  let fileInput = $state();
  // Démarrage avec Windows : proposé coché, pour que l'extension marche toujours.
  let autostart = $state(true);
  const applyAutostart = () => { if (desktop && autostart) enableAutostart().catch(() => {}); };

  onMount(async () => {
    try { desktop = await call("is_desktop"); } catch {}
    try { bio = await call("bio_status"); } catch {}
    if (desktop) try { bridge = await call("bridge_info"); } catch {}
  });

  const steps = $derived([
    { id: "hello", icon: "👋", title: "Bienvenue dans Coffre-fort" },
    { id: "import", icon: "📥", title: "Récupérer tes mots de passe" },
    { id: "secure", icon: "🛟", title: "Ne jamais perdre l'accès" },
    { id: "sync", icon: "🔄", title: "Synchroniser tes appareils" },
    desktop
      ? { id: "ext", icon: "🧩", title: "Remplir dans le navigateur" }
      : { id: "autofill", icon: "📱", title: "Remplir dans les apps" },
    { id: "done", icon: "🎉", title: "C'est prêt !" },
  ]);
  const cur = $derived(steps[step]);

  function finish() {
    applyAutostart();
    localStorage.setItem("bienvenue", "faite");
    onClose();
  }
  function go(view, section) {
    applyAutostart();
    localStorage.setItem("bienvenue", "faite");
    onGo(view, section);
  }

  async function pickFile(ev) {
    const file = ev.currentTarget.files?.[0];
    ev.currentTarget.value = "";
    if (!file) return;
    if (file.name.toLowerCase().endsWith(".kdbx")) return go("settings", "import");
    try {
      const r = await call("import_text", { content: await file.text() });
      imported = r;
      onChanged?.();
    } catch (e) { notify(e, "error"); }
  }
  async function makeToken() {
    try { await call("bridge_new_token"); bridge = await call("bridge_info"); } catch (e) { notify(e, "error"); }
  }
  async function enableBio() {
    try { await call("bio_enable"); bio = await call("bio_status"); notify(`${bio.label} activé`); } catch (e) { notify(e, "error"); }
  }
  function onKey(e) {
    if (e.key === "Escape") finish();
    if (e.key === "ArrowRight" && step < steps.length - 1 && !["INPUT", "SELECT"].includes(document.activeElement?.tagName)) step++;
    if (e.key === "ArrowLeft" && step > 0 && !["INPUT", "SELECT"].includes(document.activeElement?.tagName)) step--;
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="modal-bg" role="presentation">
  <div class="modal card wiz" use:trap role="dialog" aria-modal="true" aria-labelledby="wiz-title">
    <div class="dots" aria-hidden="true">
      {#each steps as s, i}<span class:on={i === step} class:done={i < step}></span>{/each}
    </div>
    <p class="sr-only">Étape {step + 1} sur {steps.length}</p>
    {#key step}
      <div class="body">
        <div class="big" aria-hidden="true">{cur.icon}</div>
        <h2 id="wiz-title">{cur.title}</h2>

        {#if cur.id === "hello"}
          <p>Ton coffre est créé et chiffré sur cet appareil. En quelques étapes (2 minutes), on va :</p>
          <ul>
            <li>importer tes mots de passe existants ;</li>
            <li>préparer un moyen de secours si tu oublies ton mot de passe maître ;</li>
            <li>synchroniser tes appareils et remplir automatiquement tes identifiants.</li>
          </ul>
          <p class="muted small">Chaque étape peut être passée et refaite plus tard dans les Réglages.</p>
        {:else if cur.id === "import"}
          <p>Exporte tes mots de passe depuis ton ancien outil, puis choisis le fichier :</p>
          <ul class="how">
            <li><b>Chrome / Edge / Opera GX</b> : Paramètres → Mots de passe → ⋮ → <i>Exporter les mots de passe</i> (fichier CSV).</li>
            <li><b>Bitwarden</b> : Outils → Exporter le coffre → format <i>.json</i> ou <i>.csv</i> (non chiffré).</li>
            <li><b>KeePass / KeePassXC</b> : choisis directement le fichier <i>.kdbx</i>.</li>
            <li>Aussi : 1Password, LastPass, Dashlane, RoboForm, Proton Pass, CSV, et le format standard <i>CXF</i> (passkeys comprises).</li>
          </ul>
          <input bind:this={fileInput} type="file" accept=".csv,.json,.xml,.txt,.kdbx,text/*,application/json" hidden onchange={pickFile} />
          <button class="primary" onclick={() => fileInput.click()}>📂 Choisir le fichier exporté…</button>
          {#if imported}
            <p class="ok" role="status">✓ {imported.imported} élément(s) importé(s){imported.skipped ? `, ${imported.skipped} ignoré(s)` : ""}. Pense à supprimer le fichier exporté : il n'est pas chiffré.</p>
          {/if}
        {:else if cur.id === "secure"}
          <p>Personne (pas même nous) ne peut retrouver ton mot de passe maître. Crée un <b>kit de récupération</b> : une clé à imprimer ou noter, rangée en lieu sûr.</p>
          <div class="row wrap">
            <button class="primary" onclick={() => go("settings", "kit")}>🛟 Créer mon kit de récupération</button>
            {#if bio?.available && !bio.enabled}
              <button onclick={enableBio}>🫆 Activer {bio.label}</button>
            {:else if bio?.enabled}
              <span class="ok">✓ {bio.label} activé</span>
            {/if}
          </div>
          <p class="muted small">Avec {bio?.available ? bio.label : "un code PIN"}, tu déverrouilles en un geste sur cet appareil ; le mot de passe maître reste demandé de temps en temps.</p>
        {:else if cur.id === "sync"}
          <p>Tes appareils partagent le même coffre via un <b>dépôt GitHub privé</b> à toi. Seul le fichier chiffré y est envoyé.</p>
          <ol class="how">
            <li>Sur github.com, crée un dépôt <b>privé</b> (par exemple <span class="mono">coffre-sync</span>).</li>
            <li>Crée un jeton <i>fine-grained</i> limité à ce dépôt, permission <i>Contents : Read and write</i>.</li>
            <li>Colle le nom du dépôt et le jeton dans Réglages → Synchronisation.</li>
            <li>Sur le téléphone : « Depuis GitHub » puis scanne le QR code affiché par le PC.</li>
          </ol>
          <button class="primary" onclick={() => go("settings", "synchro")}>🔄 Configurer la synchronisation</button>
        {:else if cur.id === "ext"}
          <p>L'extension propose tes identifiants dès que tu cliques dans un champ, comme Google.</p>
          <ol class="how">
            <li>Télécharge <span class="mono">coffre-fort-extension.zip</span> sur la page des versions et décompresse-le.</li>
            <li>Ouvre <span class="mono">opera://extensions</span> (ou <span class="mono">chrome://extensions</span>), active le <b>mode développeur</b>, puis <b>Charger l'extension non empaquetée</b> et choisis le dossier.</li>
            <li>Dans les options de l'extension, colle le jeton d'appairage ci-dessous.</li>
          </ol>
          <div class="row wrap">
            <button onclick={() => call("open_releases")}>↗ Page des versions</button>
            {#if bridge?.token}
              <button class="primary" onclick={() => copyText(bridge.token, "Jeton copié")}>📋 Copier le jeton d'appairage</button>
            {:else}
              <button class="primary" onclick={makeToken}>Créer un jeton d'appairage</button>
            {/if}
          </div>
          <label class="auto"><input type="checkbox" bind:checked={autostart} /> Lancer Coffre-fort au démarrage de Windows (recommandé : l'extension fonctionne dès l'allumage)</label>
        {:else if cur.id === "autofill"}
          <p>Coffre-fort peut proposer tes identifiants dans les applications et le navigateur du téléphone.</p>
          <button class="primary" onclick={() => call("autofill_settings").catch((e) => notify(e, "error"))}>📱 Choisir Coffre-fort comme service de remplissage</button>
          <p class="muted small">Android ouvre ses paramètres : sélectionne « Coffre-fort » puis reviens ici.</p>
        {:else}
          <p>Ton coffre est prêt. Quelques raccourcis utiles :</p>
          <ul>
            <li><b>Ctrl+K</b> : chercher un élément et le copier sans la souris ;</li>
            <li><b>Ctrl+N</b> : nouvel élément ; <b>Ctrl+L</b> : verrouiller ;</li>
            <li>le <b>Centre de sécurité</b> te dit quels mots de passe changer en priorité.</li>
          </ul>
        {/if}
      </div>
    {/key}

    <div class="row foot">
      {#if step > 0 && step < steps.length - 1}
        <button class="ghost" onclick={() => step--}>← Retour</button>
      {/if}
      <span class="grow"></span>
      {#if step < steps.length - 1}
        <button class="ghost" onclick={finish}>Passer l'assistant</button>
        <button class="primary" onclick={() => step++}>{step === 0 ? "Commencer" : "Suivant →"}</button>
      {:else}
        <button class="primary" onclick={finish}>Ouvrir mon coffre</button>
      {/if}
    </div>
  </div>
</div>

<style>
  .auto { display: flex; gap: 8px; align-items: center; margin-top: 14px; font-size: 14px; color: var(--text); }
  .auto input { width: auto; }
  .wiz { width: min(560px, 94vw); max-height: 92vh; overflow: auto; }
  .dots { display: flex; gap: 6px; justify-content: center; margin-bottom: 8px; }
  .dots span { width: 8px; height: 8px; border-radius: 99px; background: var(--line); transition: width .25s, background .25s; }
  .dots span.on { width: 22px; background: var(--accent); }
  .dots span.done { background: color-mix(in srgb, var(--accent) 50%, var(--line)); }
  .body { animation: cf-slide .25s ease-out; min-height: 250px; }
  .big { font-size: 44px; text-align: center; margin: 6px 0 2px; }
  h2 { text-align: center; }
  p, li { line-height: 1.55; }
  .how { padding-left: 20px; font-size: 13px; }
  .how li { margin-bottom: 4px; }
  .ok { color: var(--ok); }
  .wrap { flex-wrap: wrap; }
  .foot { margin-top: 16px; border-top: 1px solid var(--line); padding-top: 12px; }
</style>
