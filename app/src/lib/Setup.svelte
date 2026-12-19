<script>
  import { onMount } from "svelte";
  import { call, scanQr, qrFromFile } from "../api.svelte.js";
  import VaultSwitcher from "./VaultSwitcher.svelte";
  import Strength from "./Strength.svelte";
  let { onDone } = $props();

  let mode = $state("create");
  let pw = $state(""), pw2 = $state(""), err = $state(""), busy = $state(false);
  let repo = $state(""), path = $state("coffre.cfv"), token = $state(""), totp = $state("");

  async function create(e) {
    e.preventDefault();
    err = "";
    if (pw !== pw2) return (err = "Les deux mots de passe ne correspondent pas");
    busy = true;
    try {
      await call("create_vault", { password: pw });
      onDone();
    } catch (x) { err = x; } finally { busy = false; }
  }

  let desktop = $state(true);
  onMount(async () => (desktop = await call("is_desktop")));
  function applyTransfer(text) {
    try {
      const j = JSON.parse(text);
      if (j.t !== "coffre-fort-sync") throw 0;
      repo = j.repo; path = j.path; token = j.token;
      err = "";
    } catch { err = "Ce QR code ne vient pas de Coffre-fort"; }
  }
  async function scan() { try { const t = await scanQr(); if (t) applyTransfer(t); } catch (x) { err = x; } }
  async function fromImage(ev) {
    const f = ev.currentTarget.files?.[0]; ev.currentTarget.value = "";
    if (f) try { applyTransfer(await qrFromFile(f)); } catch (x) { err = x; }
  }

  let backupContent = $state(""), backupName = $state("");
  async function pickBackup(ev) {
    const f = ev.currentTarget.files?.[0]; ev.currentTarget.value = "";
    if (f) { backupContent = await f.text(); backupName = f.name; }
  }
  async function restoreFile(e) {
    e.preventDefault();
    if (!backupContent) return (err = "Choisis d'abord le fichier de sauvegarde");
    err = ""; busy = true;
    try {
      await call("restore_file", { content: backupContent, password: pw, totpCode: totp || null });
      onDone();
    } catch (x) { err = x; } finally { busy = false; }
  }

  async function restore(e) {
    e.preventDefault();
    err = ""; busy = true;
    try {
      await call("sync_restore", { repo, path, token, password: pw, totpCode: totp || null });
      onDone();
    } catch (x) { err = x; } finally { busy = false; }
  }
</script>

<div class="center">
  <div class="card" style="width:min(440px,100%)">
    <h1>Coffre-fort</h1>
    <p class="muted">Tes mots de passe, chiffrés sur ton appareil.</p>
    <VaultSwitcher compact onChanged={onDone} />
    <div class="row modes" style="margin:16px 0 4px">
      <button class:primary={mode === "create"} onclick={() => (mode = "create")}>Nouveau coffre</button>
      <button class:primary={mode === "restore"} onclick={() => (mode = "restore")}>Depuis GitHub</button>
      <button class:primary={mode === "file"} onclick={() => (mode = "file")}>Depuis une sauvegarde</button>
    </div>

    {#if mode === "create"}
      <form onsubmit={create}>
        <label for="pw">Mot de passe maître (10 caractères minimum)</label>
        <input id="pw" type="password" bind:value={pw} autocomplete="new-password" />
        <Strength password={pw} />
        <label for="pw2">Confirmer</label>
        <input id="pw2" type="password" bind:value={pw2} autocomplete="new-password" />
        <p class="muted" style="font-size:12px">Il n'existe aucun moyen de récupérer ce mot de passe s'il est perdu. Note-le en lieu sûr.</p>
        <button class="primary" style="width:100%" disabled={busy}>{busy ? "Création…" : "Créer le coffre"}</button>
      </form>
    {:else if mode === "file"}
      <form onsubmit={restoreFile}>
        <p class="muted" style="font-size:13px">Fichier <span class="mono">.cfv</span> créé par une sauvegarde automatique ou par « Sauvegarde chiffrée ».</p>
        <label class="filebtn">📂 {backupName || "Choisir le fichier…"}<input type="file" accept=".cfv,application/json" onchange={pickBackup} hidden /></label>
        <label for="fpw">Mot de passe maître</label>
        <input id="fpw" type="password" bind:value={pw} />
        <label for="ftotp">Code 2FA (si activée)</label>
        <input id="ftotp" bind:value={totp} inputmode="numeric" maxlength="8" />
        <button class="primary" style="width:100%;margin-top:16px" disabled={busy}>{busy ? "Restauration…" : "Restaurer"}</button>
      </form>
    {:else}
      <form onsubmit={restore}>
        <p class="muted" style="font-size:13px">Sur le PC : Réglages → Synchronisation → « Transférer vers un autre appareil », puis scanne le QR code.</p>
        <div class="row">
          {#if !desktop}<button type="button" class="primary" onclick={scan}>📷 Scanner le QR du PC</button>{/if}
          <label class="filebtn">🖼️ Depuis une image<input type="file" accept="image/*" onchange={fromImage} hidden /></label>
        </div>
        <label for="repo">Dépôt GitHub privé (propriétaire/nom)</label>
        <input id="repo" bind:value={repo} placeholder="Orhuk44/coffre-sync" />
        <label for="path">Fichier dans le dépôt</label>
        <input id="path" bind:value={path} />
        <label for="tok">Jeton GitHub</label>
        <input id="tok" type="password" bind:value={token} placeholder="github_pat_…" />
        <label for="rpw">Mot de passe maître</label>
        <input id="rpw" type="password" bind:value={pw} />
        <label for="rtotp">Code 2FA (si activée)</label>
        <input id="rtotp" bind:value={totp} inputmode="numeric" maxlength="8" />
        <button class="primary" style="width:100%;margin-top:16px" disabled={busy}>{busy ? "Récupération…" : "Récupérer"}</button>
      </form>
    {/if}
    {#if err}<div class="error">{err}</div>{/if}
  </div>
</div>

<style>
  .modes { flex-wrap: wrap; }
  .modes button { flex: 1 1 auto; min-width: 0; }
  .filebtn { display: inline-block; margin: 0; color: var(--text); font-size: 14px; background: var(--bg3); border: 1px solid var(--line); border-radius: 8px; padding: 8px 14px; cursor: pointer; }
</style>
