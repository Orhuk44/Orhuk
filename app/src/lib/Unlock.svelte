<script>
  import { onMount } from "svelte";
  import { call } from "../api.svelte.js";
  import { listen } from "@tauri-apps/api/event";
  import Strength from "./Strength.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import VaultSwitcher from "./VaultSwitcher.svelte";
  let { status, onDone } = $props();
  let mode = $state(status.pin_enabled ? "pin" : "password");
  let pw = $state(""), code = $state(""), pin = $state(""), err = $state(""), busy = $state(false);
  let rec = $state(""), np = $state(""), np2 = $state("");
  let caps = $state(false);
  const capsCheck = (e) => { if (e.getModifierState) caps = e.getModifierState("CapsLock"); };

  async function run(fn) {
    err = ""; busy = true;
    try { await fn(); onDone(); } catch (x) { err = x; } finally { busy = false; }
  }
  // Windows Hello / empreinte : proposé tout de suite s'il est activé.
  let bio = $state(null);
  const unlockBio = () => run(() => call("unlock_bio"));
  onMount(async () => {
    try { bio = await call("bio_status"); } catch { bio = null; }
    // Seulement au lancement de l'app, pas après chaque verrouillage.
    if (bio?.enabled && bio.available && !window.__bioTried) { window.__bioTried = true; unlockBio(); }
  });
  // L'extension a besoin du coffre : la fenêtre vient d'être affichée pour ça.
  onMount(() => {
    const un = listen("unlock-request", () => { if (bio?.enabled && bio.available && !busy) unlockBio(); });
    return () => un.then((f) => f());
  });
  // Clé de sécurité FIDO2 (YubiKey) enregistrée sur ce PC.
  let seckey = $state(null);
  onMount(() => { call("seckey_status").then((k) => (seckey = k)).catch(() => {}); });
  const unlockKey = () => run(() => call("unlock_seckey"));
  const submitPw = (e) => { e.preventDefault(); run(() => call("unlock", { password: pw, totpCode: status.totp_required ? code : null })); };
  const submitPin = (e) => { e.preventDefault(); run(async () => { try { await call("unlock_pin", { pin }); } finally { pin = ""; } }); };
  const submitRec = (e) => {
    e.preventDefault();
    if (np !== np2) { err = "Les deux mots de passe ne correspondent pas"; return; }
    run(() => call("recover_and_reset", { code: rec, newPassword: np }));
  };
</script>

<div class="center">
  <div class="card" style="width:min(400px,100%)">
    <div class="lockicon" aria-hidden="true">🔒</div>
    <h1 style="text-align:center">Coffre verrouillé</h1>
    <span class="lab" id="vault-l">Coffre sélectionné</span>
    <div class="vault" aria-labelledby="vault-l"><VaultSwitcher compact onChanged={onDone} /></div>

    {#if bio?.enabled && bio.available}
      <button class="primary bio" disabled={busy} onclick={unlockBio}>
        <span class="bioicon" aria-hidden="true">{bio.label === "Windows Hello" ? "🙂" : "🫆"}</span>
        Déverrouiller avec {bio.label}
      </button>
      <div class="or muted"><span>ou</span></div>
    {/if}
    {#if seckey?.available && seckey.keys.length}
      <button class="bio" disabled={busy} onclick={unlockKey}>
        <span class="bioicon" aria-hidden="true">🔑</span>
        Déverrouiller avec ma clé de sécurité
      </button>
      <div class="or muted"><span>ou</span></div>
    {/if}

    {#if mode === "pin"}
      <form onsubmit={submitPin}>
        <label for="pin">Code PIN</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="pin" type="password" inputmode="numeric" bind:value={pin} autofocus maxlength="12" style="text-align:center;font-size:22px;letter-spacing:.3em" />
        <button class="primary" style="width:100%;margin-top:16px" disabled={busy || pin.length < 4}>{busy ? "…" : "Déverrouiller"}</button>
      </form>
      <button class="ghost link" onclick={() => { mode = "password"; err = ""; }}>Utiliser le mot de passe maître</button>
    {:else if mode === "password"}
      <form onsubmit={submitPw}>
        <label for="pw">Mot de passe maître</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="pw" type="password" bind:value={pw} autofocus autocomplete="current-password" onkeydown={capsCheck} onkeyup={capsCheck} />
        {#if caps}<div class="caps" role="status">⇪ Verrouillage des majuscules activé</div>{/if}
        {#if status.totp_required}
          <label for="code">Code de ton application 2FA</label>
          <input id="code" bind:value={code} inputmode="numeric" maxlength="8" autocomplete="one-time-code" />
        {/if}
        <button class="primary" style="width:100%;margin-top:16px" disabled={busy || !pw}>{busy ? "Déverrouillage…" : "Déverrouiller"}</button>
      </form>
      <div class="row" style="justify-content:space-between">
        {#if status.pin_enabled}<button class="ghost link" onclick={() => { mode = "pin"; err = ""; }}>Code PIN</button>{:else}<span></span>{/if}
        {#if status.has_recovery || status.has_emergency}<button class="ghost link" onclick={() => { mode = "recovery"; err = ""; }}>Mot de passe oublié ?</button>{/if}
      </div>
    {:else}
      <form onsubmit={submitRec}>
        <p class="muted">Saisis la clé de récupération de ton kit d'urgence{status.has_emergency ? ", ou les parts d'accès d'urgence de tes proches (une par ligne)" : ""}, puis choisis un nouveau mot de passe maître.</p>
        <label for="rec">{status.has_emergency ? "Clé de récupération ou parts d'urgence" : "Clé de récupération"}</label>
        {#if status.has_emergency}
          <textarea id="rec" class="mono" rows="4" bind:value={rec} placeholder={"XXXX-XXXX-…\nou\nCF-2-1-…\nCF-2-3-…"} autocomplete="off"></textarea>
        {:else}
          <input id="rec" class="mono" bind:value={rec} placeholder="XXXX-XXXX-XXXX-…" autocomplete="off" />
        {/if}
        <label for="np">Nouveau mot de passe maître</label>
        <input id="np" type="password" bind:value={np} autocomplete="new-password" />
        <Strength password={np} />
        <label for="np2">Confirmer</label>
        <input id="np2" type="password" bind:value={np2} autocomplete="new-password" />
        <button class="primary" style="width:100%;margin-top:16px" disabled={busy || !rec || !np}>{busy ? "…" : "Récupérer le coffre"}</button>
      </form>
      <button class="ghost link" onclick={() => { mode = "password"; err = ""; }}>Retour</button>
    {/if}
    <ErrorBox error={err} />
  </div>
</div>

<style>
  .lockicon { text-align: center; font-size: 40px; animation: cf-rise .3s ease-out; }
  .lab { display: block; color: var(--muted); font-size: 12px; margin: 14px 0 5px; }
  .vault :global(.cur) { font-size: 16px; font-weight: 600; padding: 10px 14px; border-color: color-mix(in srgb, var(--accent) 45%, var(--line)); }
  .bio { width: 100%; margin: 14px 0 0; padding: 13px; font-size: 15px; display: flex; gap: 10px; justify-content: center; align-items: center; }
  .bioicon { font-size: 20px; }
  .or { display: flex; align-items: center; gap: 10px; font-size: 12px; margin: 10px 0 -4px; }
  .or::before, .or::after { content: ""; flex: 1; border-top: 1px solid var(--line); }
  .caps { color: var(--warn); font-size: 13px; margin-top: 4px; }
  .link { color: var(--accent); margin-top: 10px; padding: 6px 4px; font-size: 13px; }
</style>
