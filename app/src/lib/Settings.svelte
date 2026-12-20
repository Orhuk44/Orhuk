<script>
  import { onMount } from "svelte";
  import { save, ask, open, langSetting, setLang, loc } from "./i18n.js";
  import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";
  import { call, notify, copyText } from "../api.svelte.js";
  import Strength from "./Strength.svelte";
  import EmergencyKit from "./EmergencyKit.svelte";
  import RecoveryKit from "./RecoveryKit.svelte";
  import Sharing from "./Sharing.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { checkForUpdate, pending, applyUpdate, autoEnabled, setAutoEnabled } from "./updates.svelte.js";
  let majAuto = $state(autoEnabled());
  import { getAppearance, setAppearance, THEMES, ACCENTS, SIZES } from "./appearance.js";
  let updating = $state("");
  async function updateNow() {
    updating = "Recherche…";
    await checkForUpdate(true, (m) => (updating = m));
    updating = "";
  }

  let look = $state(getAppearance());
  const setLook = (patch) => (look = setAppearance(patch));
  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => {});
  let agent = $state(null);
  call("ssh_agent_status").then((a) => (agent = a)).catch(() => {});
  async function toggleAgent() {
    try { agent = await call("ssh_agent_set", { enabled: !agent.enabled }); notify(agent.enabled ? "Agent SSH activé" : "Agent SSH désactivé"); }
    catch (e) { notify(e, "error"); }
  }
  let autofill = $state(null);
  let browsers = $state([]);
  const refreshAutofill = () => {
    call("autofill_status").then((a) => (autofill = a)).catch(() => {});
    call("autofill_browsers").then((b) => (browsers = b || [])).catch(() => {});
  };
  refreshAutofill();
  // Revient de l'écran des paramètres d'Android : met l'état à jour.
  onMount(() => {
    const f = () => { if (!document.hidden) refreshAutofill(); };
    document.addEventListener("visibilitychange", f);
    return () => document.removeEventListener("visibilitychange", f);
  });
  async function openAutofill() {
    try { await call("autofill_settings"); } catch (e) { notify(e, "error"); }
  }
  async function openPasskeys() {
    try {
      const ok = await call("passkey_provider_settings");
      if (!ok) notify("Les clés d'accès dans les apps demandent Android 14 ou plus récent", "error");
    } catch (e) { notify(e, "error"); }
  }
  let cli = $state(null);
  const refreshCli = () => call("cli_status").then((c) => (cli = c)).catch(() => {});
  refreshCli();
  let seckey = $state(null);
  let seckeyName = $state("");
  let seckeyBusy = $state(false);
  call("seckey_status").then((k) => (seckey = k)).catch(() => {});
  async function addSeckey() {
    seckeyBusy = true;
    try { await call("seckey_add", { name: seckeyName }); seckeyName = ""; seckey = await call("seckey_status"); notify("Clé de sécurité enregistrée"); }
    catch (e) { notify(e, "error"); } finally { seckeyBusy = false; }
  }
  async function removeSeckey(k) {
    if (!(await ask(`Retirer « ${k.name} » ? Elle ne pourra plus déverrouiller ce coffre.`, { title: "Clé de sécurité", kind: "warning", okLabel: "Retirer", cancelLabel: "Annuler" }))) return;
    try { await call("seckey_remove", { id: k.id }); seckey = await call("seckey_status"); } catch (e) { notify(e, "error"); }
  }
  async function openBrowser(b) {
    try {
      const r = await call("autofill_browser_open", { package: b.package });
      if (r === "app") notify(`Dans ${b.name} : Paramètres › Saisie automatique › « Remplir avec un autre service », puis redémarre ${b.name}.`);
    } catch (e) { notify(e, "error"); }
  }
  let bio = $state(null);
  call("bio_status").then((b) => (bio = b)).catch(() => {});
  let backup = $state(null);
  call("backup_get").then((b) => (backup = b)).catch(() => {});
  async function chooseBackupDir() {
    const dir = await open({ directory: true, title: "Dossier des sauvegardes automatiques" });
    if (!dir) return;
    try { backup = await call("backup_set", { dir, keep: backup?.keep || 14 }); notify("Sauvegarde automatique activée"); }
    catch (e) { notify(e, "error"); }
  }
  async function setBackupKeep() {
    try { backup = await call("backup_set", { dir: backup.dir, keep: Number(backup.keep) }); } catch (e) { notify(e, "error"); }
  }
  async function stopBackup() {
    backup = await call("backup_set", { dir: null, keep: backup.keep });
    notify("Sauvegarde automatique désactivée");
  }
  async function backupNow() {
    try { await call("backup_now"); backup = await call("backup_get"); notify("Sauvegarde faite"); } catch (e) { notify(e, "error"); }
  }
  let hibpKey = $state("");
  async function saveHibp() {
    try {
      s = await call("set_hibp_key", { key: hibpKey });
      hibpKey = "";
      notify(s.hibp_key_set ? "Clé API enregistrée (chiffrée dans le coffre)" : "Clé API retirée");
    } catch (e) { notify(e, "error"); }
  }

  let { onChanged, section = null } = $props();
  // Ouverture directe d'une rubrique (assistant de bienvenue, centre de sécurité).
  $effect(() => {
    if (!s || !section) return;
    setTimeout(() => document.getElementById(`r-${section}`)?.scrollIntoView({ behavior: "smooth", block: "start" }), 60);
  });
  let s = $state(null);
  let desktop = $state(true);
  let lockSecs = $state(300), clipSecs = $state(20);

  // 2FA
  let setup = $state(null), setupCode = $state(""), disableCode = $state("");
  // Mot de passe maître
  let cur = $state(""), np = $state(""), np2 = $state("");
  // Synchro
  let repo = $state(""), path = $state("coffre.cfv"), token = $state(""), syncBusy = $state(false);
  // Extension
  let bridge = $state(null);

  async function load() {
    s = await call("get_settings");
    lockSecs = s.auto_lock_secs;
    clipSecs = s.clipboard_clear_secs;
    repo = s.sync_repo ?? "";
    path = s.sync_path ?? "coffre.cfv";
    desktop = await call("is_desktop");
    if (desktop) bridge = await call("bridge_info");
  }
  onMount(load);

  async function saveTimers() {
    s = await call("set_timers", { autoLockSecs: Number(lockSecs), clipboardClearSecs: Number(clipSecs) });
    notify("Réglages enregistrés");
    onChanged();
  }

  async function begin2fa() {
    setup = await call("totp_setup_begin");
    setupCode = "";
  }
  async function confirm2fa() {
    try {
      await call("totp_setup_confirm", { secret: setup.secret, code: setupCode });
      setup = null;
      notify("2FA activée : le code sera demandé à chaque déverrouillage");
      await load(); onChanged();
    } catch (e) { notify(e, "error"); }
  }
  async function disable2fa() {
    try {
      await call("totp_disable", { code: disableCode });
      disableCode = "";
      notify("2FA désactivée");
      await load(); onChanged();
    } catch (e) { notify(e, "error"); }
  }

  async function changePw() {
    if (np !== np2) return notify("Les deux mots de passe ne correspondent pas", "error");
    try {
      await call("change_master_password", { current: cur, newPassword: np });
      cur = np = np2 = "";
      notify("Mot de passe maître changé");
      onChanged();
    } catch (e) { notify(e, "error"); }
  }

  async function configureSync() {
    syncBusy = true;
    try {
      const r = await call("sync_configure", { repo, path, token });
      token = "";
      notify(r.created_remote ? "Synchro activée : coffre envoyé sur GitHub" : "Synchro activée et fusionnée");
      await load(); onChanged();
    } catch (e) { notify(e, "error"); } finally { syncBusy = false; }
  }
  let transferQr = $state(null);
  async function showTransfer() {
    try { transferQr = await call("sync_transfer_qr"); } catch (e) { notify(e, "error"); }
  }
  async function disableSync() {
    await call("sync_disable");
    notify("Synchro désactivée (le fichier reste sur GitHub)");
    await load(); onChanged();
  }

  let fileInput = $state();
  async function doImport(ev) {
    const file = ev.currentTarget.files?.[0];
    ev.currentTarget.value = "";
    if (!file) return;
    if (file.name.toLowerCase().endsWith(".kdbx")) {
      const buf = new Uint8Array(await file.arrayBuffer());
      let bin = "";
      for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
      kdbx = { data: btoa(bin), password: "", keyfile: null, keyfileName: "", busy: false };
      return;
    }
    try {
      const r = await call("import_text", { content: await file.text() });
      notify(`${r.format} : ${r.imported} importé(s), ${r.skipped} ignoré(s)`);
      onChanged();
    } catch (e) { notify(e, "error"); }
  }
  let kdbx = $state(null); // { data, password, keyfile, keyfileName, busy }
  async function pickKeyfile(ev) {
    const file = ev.currentTarget.files?.[0];
    ev.currentTarget.value = "";
    if (!file || !kdbx) return;
    const buf = new Uint8Array(await file.arrayBuffer());
    let bin = "";
    for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    kdbx.keyfile = btoa(bin);
    kdbx.keyfileName = file.name;
  }
  // Alias e-mail (SimpleLogin / addy.io).
  let alias = $state({ provider: "simplelogin", domain: "", configured: false, key: "" });
  onMount(async () => { try { const a = await call("alias_settings_get"); alias = { ...a, key: "" }; } catch {} });
  async function saveAlias(e) {
    e.preventDefault();
    try {
      await call("alias_settings_set", { provider: alias.provider, apiKey: alias.key, domain: alias.domain });
      const a = await call("alias_settings_get"); alias = { ...a, key: "" };
      notify(alias.configured ? "Service d'alias enregistré (clé chiffrée dans le coffre)" : "Alias e-mail désactivés");
    } catch (err) { notify(err, "error"); }
  }
  async function testAlias() {
    try { const a = await call("alias_create", { site: "test.coffre-fort" }); notify(`Alias de test créé : ${a}`); } catch (err) { notify(err, "error"); }
  }
  // Mode voyage.
  let travel = $state(null), keepTravel = $state([]);
  async function loadTravel() {
    try { travel = await call("travel_status"); keepTravel = travel.vaults.filter((v) => !v.synced).map((v) => v.id); } catch {}
  }
  onMount(loadTravel);
  async function startTravel() {
    const hide = travel.vaults.filter((v) => v.id !== "principal" && !keepTravel.includes(v.id));
    if (!hide.length) return notify("Décoche au moins un coffre à cacher", "error");
    if (!(await ask(`Retirer de cet appareil : ${hide.map((v) => v.name).join(", ")} ? Ils seront récupérés depuis GitHub au retour (jeton et mot de passe demandés).`, { title: "Mode voyage", kind: "warning", okLabel: "Activer", cancelLabel: "Annuler" }))) return;
    try { travel = await call("travel_enable", { keep: keepTravel }); notify("Mode voyage activé"); onChanged?.(); } catch (err) { notify(err, "error"); }
  }
  async function restoreTravel(h) {
    try {
      await call("travel_restore", { id: h.id });
      localStorage.setItem("restaurer", JSON.stringify({ repo: h.repo, path: h.path }));
      notify(`« ${h.name} » est de retour dans la liste : récupère-le depuis GitHub`);
      location.reload();
    } catch (err) { notify(err, "error"); }
  }
  // Raccourcis globaux personnalisables.
  let keys = $state({ quick: "Ctrl+Shift+Space", autotype: "Ctrl+Alt+A" });
  onMount(async () => {
    try { const p = await call("prefs_get"); keys = { quick: p.quick_shortcut, autotype: p.autotype_shortcut }; } catch {}
  });
  async function saveKeys(e) {
    e.preventDefault();
    try {
      const r = await call("shortcuts_set", { quick: keys.quick, autotype: keys.autotype });
      keys = { quick: r.quick, autotype: r.autotype };
      notify(r.busy.length ? `Enregistré, mais déjà utilisé par une autre application : ${r.busy.join(", ")}` : "Raccourcis enregistrés", r.busy.length ? "error" : "info");
    } catch (err) { notify(err, "error"); }
  }
  // Saisie d'un raccourci : on appuie sur la combinaison voulue.
  function captureKey(e, which) {
    if (["Tab", "Escape"].includes(e.key)) return;
    e.preventDefault();
    if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
    const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
    const code = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
    keys[which] = [...mods, code].join("+");
  }
  async function importKdbx(e) {
    e.preventDefault();
    kdbx.busy = true;
    try {
      const r = await call("import_kdbx", { dataBase64: kdbx.data, password: kdbx.password, keyfileBase64: kdbx.keyfile });
      kdbx = null;
      notify(`${r.format} : ${r.imported} importé(s), ${r.skipped} ignoré(s)`);
      onChanged();
    } catch (err) { notify(err, "error"); if (kdbx) kdbx.busy = false; }
  }
  async function doExportCsv() {
    const ok = await ask("Le fichier CSV contiendra tous tes mots de passe EN CLAIR. Continuer ?", { title: "Attention", kind: "warning", okLabel: "Exporter", cancelLabel: "Annuler" });
    if (!ok) return;
    const p = await save({ defaultPath: "coffre-export.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (p) { await call("export_csv", { path: p }); notify("Export CSV créé : supprime-le après usage"); }
  }
  async function doExportCxf() {
    const ok = await ask("Le fichier CXF (format standard d'échange, lisible par Bitwarden, 1Password, Apple, Google…) contiendra tous tes secrets EN CLAIR, passkeys comprises. Continuer ?", { title: "Attention", kind: "warning", okLabel: "Exporter", cancelLabel: "Annuler" });
    if (!ok) return;
    const p = await save({ defaultPath: "coffre-export.cxf.json", filters: [{ name: "CXF", extensions: ["json"] }] });
    if (p) { await call("export_cxf", { path: p }); notify("Export CXF créé : supprime-le après usage"); }
  }
  async function doBackup() {
    const p = await save({ defaultPath: "coffre-sauvegarde.cfv", filters: [{ name: "Coffre chiffré", extensions: ["cfv"] }] });
    if (p) { await call("export_backup", { path: p }); notify("Sauvegarde chiffrée créée"); }
  }

  // Récupération et code PIN
  let status = $state(null), kitCode = $state(null), newPin = $state("");
  async function loadStatus() { status = await call("status"); }
  onMount(loadStatus);
  async function createRecovery() {
    if (status?.has_recovery && !(await ask("Créer une nouvelle clé de récupération ? L'ancienne ne fonctionnera plus.", { title: "Kit d'urgence", kind: "warning", okLabel: "Créer", cancelLabel: "Annuler" }))) return;
    kitCode = await call("recovery_create");
    await loadStatus(); onChanged();
  }
  let emergency = $state(null), emHolders = $state(["", "", ""]), emThreshold = $state(2), emKit = $state(null);
  call("emergency_info").then((i) => (emergency = i)).catch(() => {});
  async function createEmergency() {
    const holders = emHolders.map((h) => h.trim()).filter(Boolean);
    if (emergency && !(await ask("Remplacer l'accès d'urgence actuel ? Les parts déjà remises ne fonctionneront plus.", { title: "Accès d'urgence", kind: "warning", okLabel: "Remplacer", cancelLabel: "Annuler" }))) return;
    try {
      const shares = await call("emergency_create", { threshold: Math.min(emThreshold, holders.length), holders });
      emKit = { shares, holders, threshold: Math.min(emThreshold, holders.length) };
      emergency = await call("emergency_info");
      await loadStatus(); onChanged();
    } catch (e) { notify(e, "error"); }
  }
  async function removeEmergency() {
    if (!(await ask("Supprimer l'accès d'urgence ? Les parts remises à tes proches ne serviront plus à rien.", { title: "Accès d'urgence", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" }))) return;
    await call("emergency_remove");
    emergency = null;
    await loadStatus(); onChanged();
  }
  async function setPin() {
    try { await call("pin_set", { pin: newPin }); newPin = ""; notify("Code PIN activé sur cet appareil"); await loadStatus(); }
    catch (e) { notify(e, "error"); }
  }
  async function clearPin() { await call("pin_clear"); notify("Code PIN désactivé"); await loadStatus(); }

  let autostart = $state(false);
  let closeToTray = $state(true);
  onMount(async () => {
    if (await call("is_desktop")) {
      try { autostart = await isEnabled(); } catch {}
      try { closeToTray = (await call("prefs_get")).close_to_tray; } catch {}
    }
  });
  async function toggleCloseToTray() {
    try { await call("prefs_set", { closeToTray }); } catch (e) { notify(e, "error"); closeToTray = !closeToTray; }
  }
  async function copyDiag() {
    try { await copyText(await call("diag_get"), "Journal de diagnostic copié"); } catch (e) { notify(e, "error"); }
  }
  async function toggleAutostart() {
    try {
      if (autostart) await enable(); else await disable();
      notify(autostart ? "Coffre-fort démarrera avec Windows (dans la zone de notification)" : "Démarrage automatique désactivé");
    } catch (e) { notify(e, "error"); autostart = !autostart; }
  }

  async function newToken() {
    await call("bridge_new_token");
    bridge = await call("bridge_info");
  }

  const durations = [[60, "1 min"], [300, "5 min"], [900, "15 min"], [1800, "30 min"], [3600, "1 h"], [0, "Jamais"]];
  const fmt = (ms) => (ms ? new Date(ms).toLocaleString(loc()) : "jamais");
</script>

<h2>Réglages</h2>
{#if kdbx}
  <div class="modal-bg" role="presentation">
    <form class="modal card" onsubmit={importKdbx}>
      <h3>Importer depuis KeePass</h3>
      <label for="kp">Mot de passe du fichier KeePass</label>
      <!-- svelte-ignore a11y_autofocus -->
      <input id="kp" type="password" bind:value={kdbx.password} autofocus />
      <label class="filepick">🔑 {kdbx.keyfileName ? `Fichier-clé : ${kdbx.keyfileName}` : "Ajouter un fichier-clé (si ta base en utilise un)"}<input type="file" hidden onchange={pickKeyfile} /></label>
      <p class="muted small">Avec un fichier-clé, le mot de passe peut rester vide si ta base n'en a pas.</p>
      <div class="row" style="justify-content:flex-end;margin-top:14px">
        <button type="button" class="ghost" onclick={() => (kdbx = null)}>Annuler</button>
        <button class="primary" disabled={kdbx.busy}>{kdbx.busy ? "Ouverture…" : "Importer"}</button>
      </div>
    </form>
  </div>
{/if}
{#if kitCode}<RecoveryKit code={kitCode} onClose={() => (kitCode = null)} />{/if}
{#if emKit}<EmergencyKit {...emKit} onClose={() => (emKit = null)} />{/if}
{#if s}
<div class="stack">
  <section class="card" id="r-securite">
    <h3>Sécurité</h3>
    <label for="lock">Verrouillage automatique après inactivité</label>
    <select id="lock" bind:value={lockSecs} onchange={saveTimers}>
      {#each durations as [v, l]}<option value={v}>{l}</option>{/each}
    </select>
    <label for="clip">Effacer le presse-papier après</label>
    <select id="clip" bind:value={clipSecs} onchange={saveTimers}>
      {#each [[10, "10 s"], [20, "20 s"], [30, "30 s"], [60, "1 min"], [0, "Jamais"]] as [v, l]}<option value={v}>{l}</option>{/each}
    </select>
    <label for="hibp">Clé API Have I Been Pwned (facultatif : sinon, le service gratuit XposedOrNot est utilisé pour les adresses e-mail)</label>
    <div class="row">
      <input id="hibp" class="grow" type="password" autocomplete="off" bind:value={hibpKey} placeholder={s.hibp_key_set ? "Clé enregistrée — laisser vide puis Enregistrer pour la retirer" : "Clé obtenue sur haveibeenpwned.com/API/Key"} />
      <button onclick={saveHibp}>Enregistrer</button>
    </div>
  </section>

  <section class="card" id="r-alias">
    <h3>Alias e-mail</h3>
    <p class="muted">À l'inscription sur un site, l'extension peut créer une adresse jetable qui transfère vers ta vraie boîte : en cas de fuite ou de spam, tu supprimes l'alias. Il faut un compte gratuit SimpleLogin ou addy.io et sa clé API.</p>
    <form onsubmit={saveAlias}>
      <label for="al-p">Service</label>
      <select id="al-p" bind:value={alias.provider}>
        <option value="simplelogin">SimpleLogin (simplelogin.io › API Keys)</option>
        <option value="addy">addy.io (Paramètres › API)</option>
        <option value="">Aucun (désactivé)</option>
      </select>
      {#if alias.provider}
        <label for="al-k">Clé API</label>
        <input id="al-k" type="password" autocomplete="off" bind:value={alias.key} placeholder={alias.configured ? "Clé enregistrée — laisser vide pour la garder" : "Colle la clé API"} />
        {#if alias.provider === "addy"}
          <label for="al-d">Domaine des alias (facultatif, ex. anonaddy.me ou ton domaine)</label>
          <input id="al-d" bind:value={alias.domain} placeholder="anonaddy.me" />
        {/if}
      {/if}
      <div class="row" style="margin-top:10px"><button class="primary">Enregistrer</button>{#if alias.configured}<button type="button" class="ghost" onclick={testAlias}>Créer un alias de test</button>{/if}</div>
    </form>
  </section>

  {#if travel && (travel.vaults.length > 1 || travel.active)}
    <section class="card" id="r-voyage">
      <h3>Mode voyage {travel.active ? "· activé" : ""}</h3>
      <p class="muted">Avant un passage de frontière, retire de l'appareil les coffres sensibles : leur fichier est effacé, ils restent sur GitHub. Au retour, récupère-les avec ton jeton et leur mot de passe. Seuls les coffres synchronisés peuvent être cachés ; le coffre principal reste toujours.</p>
      {#if travel.active}
        <p><b>Coffres cachés :</b></p>
        {#each travel.hidden as h}
          <div class="row"><span class="grow">🧳 {h.name} <span class="muted small">({h.repo})</span></span><button onclick={() => restoreTravel(h)}>Récupérer</button></div>
        {/each}
      {/if}
      {#each travel.vaults.filter((v) => v.id !== "principal") as v}
        <label class="check"><input type="checkbox" value={v.id} bind:group={keepTravel} disabled={!v.synced} /> Garder « {v.name} » en voyage {v.synced ? "" : "(pas synchronisé : reste sur l'appareil)"}</label>
      {/each}
      {#if travel.vaults.some((v) => v.id !== "principal" && v.synced)}
        <button class="primary" style="margin-top:10px" onclick={startTravel}>🧳 Activer le mode voyage</button>
      {/if}
    </section>
  {/if}

  <section class="card" id="r-apparence">
    <h3>Apparence</h3>
    <label for="theme">Thème (sur cet appareil)</label>
    <select id="theme" value={look.theme} onchange={(e) => setLook({ theme: e.currentTarget.value })}>
      {#each THEMES as [v, l]}<option value={v}>{l}</option>{/each}
    </select>
    <span class="lab" id="accent-l">Couleur d'accent</span>
    <div class="swatches" role="radiogroup" aria-labelledby="accent-l">
      {#each ACCENTS as [c, l]}
        <button class="sw" class:on={look.accent === c} style="--c:{c}" role="radio" aria-checked={look.accent === c} aria-label={l} title={l} onclick={() => setLook({ accent: c })}></button>
      {/each}
    </div>
    <label for="tsize">Taille du texte</label>
    <select id="tsize" value={look.textSize} onchange={(e) => setLook({ textSize: Number(e.currentTarget.value) })}>
      {#each SIZES as [v, l]}<option value={v}>{l} ({v} %)</option>{/each}
    </select>
    <label class="check"><input type="checkbox" checked={look.compact} onchange={(e) => setLook({ compact: e.currentTarget.checked })} /> Mode compact (plus d'éléments à l'écran)</label>
    <label class="check"><input type="checkbox" checked={look.motion === "reduce"} onchange={(e) => setLook({ motion: e.currentTarget.checked ? "reduce" : "auto" })} /> Réduire les animations</label>
    <label class="check"><input type="checkbox" checked={look.logos} onchange={(e) => { setLook({ logos: e.currentTarget.checked }); if (!e.currentTarget.checked) call("favicon_clear"); }} /> Afficher les logos des sites</label>
    <p class="muted small">Les logos sont téléchargés directement depuis chaque site (jamais via un service tiers) et gardés sur cet appareil.</p>
    <label for="langue">Langue (sur cet appareil)</label>
    <select id="langue" value={langSetting()} onchange={(e) => setLang(e.currentTarget.value)}>
      <option value="auto">Automatique</option>
      <option value="fr">Français</option>
      <option value="en">English</option>
    </select>
  </section>

  <section class="card">
    <h3>Double authentification (2FA)</h3>
    {#if s.totp_enabled}
      <p>✅ Active : un code de ton application d'authentification est demandé à chaque déverrouillage.</p>
      <div class="row"><input bind:value={disableCode} placeholder="Code actuel" inputmode="numeric" maxlength="8" style="width:140px" />
      <button class="danger" onclick={disable2fa}>Désactiver</button></div>
    {:else if setup}
      <p>Scanne ce QR code avec Google Authenticator, Aegis, Microsoft Authenticator…</p>
      <div class="qr">{@html setup.qr_svg}</div>
      <p class="muted">Ou saisis la clé : <span class="mono">{setup.secret}</span></p>
      <div class="row"><input bind:value={setupCode} placeholder="Code à 6 chiffres" inputmode="numeric" maxlength="8" style="width:160px" />
      <button class="primary" onclick={confirm2fa}>Activer</button><button onclick={() => (setup = null)}>Annuler</button></div>
    {:else}
      <p class="muted">Ajoute un code temporaire en plus du mot de passe maître.</p>
      <button onclick={begin2fa}>Activer la 2FA</button>
    {/if}
  </section>

  {#if autofill?.supported}
    <section class="card" id="r-autofill">
      <h3>Remplissage automatique dans les apps</h3>
      <p class="muted">Coffre-fort propose tes identifiants dans les applications et les navigateurs du téléphone. Coffre verrouillé, il demande ton empreinte, ton code PIN ou ton mot de passe maître. Il propose aussi d'enregistrer les nouveaux identifiants.</p>
      {#if autofill.enabled}
        <p>✅ Étape 1 : Coffre-fort est le service de saisie automatique du téléphone.</p>
        <button onclick={openAutofill}>Changer de service</button>
      {:else}
        <p>⚠️ Étape 1 : choisis Coffre-fort comme service de saisie automatique.</p>
        <button class="primary" onclick={openAutofill}>Activer le remplissage automatique</button>
      {/if}
      {#if browsers.length}
        <p style="margin-top:14px">Étape 2 : Brave, Chrome et les autres navigateurs du même type ne remplissent les sites que si tu choisis « Remplir avec un autre service » dans leurs paramètres (Saisie automatique), puis que tu les redémarres.</p>
        {#each browsers as b (b.package)}
          <div class="row" style="align-items:center;gap:10px;margin-top:6px">
            <span style="flex:1">{b.state === "on" ? "✅" : b.state === "off" ? "⚠️" : "❔"} <b>{b.name}</b> <span class="muted">{b.state === "on" ? "réglé" : b.state === "off" ? "pas encore réglé" : ""}</span></span>
            {#if b.state !== "on"}<button class:primary={b.state === "off"} onclick={() => openBrowser(b)}>Régler</button>{/if}
          </div>
        {/each}
        <p class="muted" style="margin-top:8px">Firefox remplit directement, sans réglage.</p>
      {:else}
        <p class="muted" style="margin-top:10px">Dans Chrome ou Brave : Paramètres › Saisie automatique › « Remplir avec un autre service », puis redémarre le navigateur.</p>
      {/if}
      <h3 style="margin-top:20px">Clés d'accès (passkeys)</h3>
      <p class="muted">Sur Android 14 ou plus récent, Coffre-fort peut créer et utiliser tes clés d'accès dans les apps et les navigateurs. Ce sont les mêmes que sur le PC : elles se synchronisent avec le coffre.</p>
      <button onclick={openPasskeys}>Activer Coffre-fort pour les clés d'accès</button>
    </section>
  {/if}

  <section class="card" id="r-kit">
    <h3>Kit d'urgence et déverrouillage rapide</h3>
    {#if status}
      <p>{status.has_recovery ? "✅ Une clé de récupération existe." : "⚠️ Aucune clé de récupération : si tu oublies ton mot de passe maître, le coffre sera perdu."}</p>
      <button class:primary={!status.has_recovery} onclick={createRecovery}>{status.has_recovery ? "Générer une nouvelle clé" : "Créer mon kit d'urgence"}</button>
      <h3 style="margin-top:20px">Accès d'urgence par des proches</h3>
      <p class="muted">Découpe une clé d'accès en plusieurs parts, une par personne de confiance. Seules, elles ne servent à rien ; ensemble (par exemple 2 sur 3), elles ouvrent le coffre si tu ne le peux plus. Aucun serveur : tout est sur papier.</p>
      {#if emergency}
        <p>✅ {emergency.threshold} parts sur {emergency.holders.length} : {emergency.holders.join(", ")} (créé le {new Date(emergency.created).toLocaleDateString(loc())}).</p>
      {/if}
      <details>
        <summary>{emergency ? "Refaire le partage" : "Configurer"}</summary>
        {#each emHolders as _, i}
          <div class="row" style="margin-top:6px"><input class="grow" bind:value={emHolders[i]} placeholder={`Nom du proche ${i + 1}`} />
          {#if emHolders.length > 2}<button class="icon" onclick={() => emHolders.splice(i, 1)}>✕</button>{/if}</div>
        {/each}
        <div class="row" style="margin-top:6px">
          {#if emHolders.length < 10}<button onclick={() => emHolders.push("")}>+ Ajouter un proche</button>{/if}
          <label for="emk" style="margin:0">Parts nécessaires</label>
          <select id="emk" bind:value={emThreshold} style="width:auto">
            {#each Array.from({ length: Math.max(1, emHolders.filter((h) => h.trim()).length - 1) }, (_, i) => i + 2) as n}<option value={n}>{n}</option>{/each}
          </select>
        </div>
        <button class="primary" style="margin-top:8px" disabled={emHolders.filter((h) => h.trim()).length < 2} onclick={createEmergency}>Créer les parts</button>
      </details>
      {#if emergency}<button class="danger" style="margin-top:8px" onclick={removeEmergency}>Supprimer l'accès d'urgence</button>{/if}
      {#if bio?.available || bio?.enabled}
        <h3 style="margin-top:20px">{bio.label === "Windows Hello" ? "Windows Hello" : "Empreinte digitale"} (cet appareil seulement)</h3>
        <p class="muted">{bio.label === "Windows Hello" ? "Déverrouille avec ton visage, ton empreinte ou ton code PIN Windows. La clé du coffre est protégée par ton compte Windows." : "Déverrouille avec ton empreinte. La clé du coffre est protégée par la puce de sécurité du téléphone."} <span>La 2FA n'est pas redemandée ; elle reste exigée avec le mot de passe maître.</span></p>
        {#if bio.enabled}
          <p>✅ Activé.</p>
          <button class="danger" onclick={async () => { await call("bio_disable"); bio = await call("bio_status"); }}>Désactiver</button>
        {:else}
          <button onclick={async () => { try { await call("bio_enable"); bio = await call("bio_status"); notify("Activé"); } catch (e) { notify(e, "error"); } }}>Activer {bio.label}</button>
        {/if}
      {/if}
      {#if seckey?.available || seckey?.keys?.length}
        <h3 style="margin-top:20px">Clé de sécurité FIDO2 (YubiKey…, ce PC seulement)</h3>
        <p class="muted">Déverrouille en branchant ta clé et en tapant son code PIN. Il faut une clé FIDO2 qui gère « hmac-secret » (YubiKey 5, Security Key NFC, SoloKey 2, Token2…). Enregistre de préférence une deuxième clé de secours. Le mot de passe maître marche toujours.</p>
        {#each seckey.keys as k (k.id)}
          <div class="row" style="justify-content:space-between;margin:6px 0"><span>🔑 {k.name} <span class="muted">· {new Date(k.created).toLocaleDateString(loc())}</span></span>
            <button class="danger" onclick={() => removeSeckey(k)}>Retirer</button></div>
        {/each}
        <div class="row wrap">
          <input placeholder="Nom de la clé (ex. YubiKey bleue)" bind:value={seckeyName} style="flex:1;min-width:180px" />
          <button disabled={seckeyBusy} onclick={addSeckey}>{seckeyBusy ? "Touche ta clé (2 fois)…" : "Ajouter une clé"}</button>
        </div>
      {/if}
      <h3 style="margin-top:20px">Code PIN (cet appareil seulement)</h3>
      <p class="muted">Déverrouille plus vite avec un code PIN. Après 3 erreurs, le mot de passe maître est exigé.</p>
      {#if status.pin_enabled}
        <p>✅ Code PIN actif.</p>
        <button class="danger" onclick={clearPin}>Désactiver le code PIN</button>
      {:else}
        <div class="row"><input type="password" inputmode="numeric" bind:value={newPin} placeholder="4 chiffres ou plus" maxlength="12" style="width:180px" />
        <button onclick={setPin} disabled={newPin.length < 4}>Activer</button></div>
      {/if}
    {/if}
  </section>

  <Sharing onChanged={onChanged} />

  <section class="card" id="r-motdepasse">
    <h3>Mot de passe maître</h3>
    <input type="password" bind:value={cur} placeholder="Mot de passe actuel" />
    <input type="password" bind:value={np} placeholder="Nouveau (10 caractères min.)" style="margin-top:8px" />
    <Strength password={np} />
    <input type="password" bind:value={np2} placeholder="Confirmer" style="margin-top:8px" />
    <button style="margin-top:10px" onclick={changePw} disabled={!cur || !np}>Changer</button>
  </section>

  <section class="card" id="r-synchro">
    <h3>Synchronisation (GitHub)</h3>
    {#if s.sync_repo}
      <p>✅ Synchronisé avec <b>{s.sync_repo}</b> / {s.sync_path}<br /><span class="muted">Dernière synchro : {fmt(s.last_sync)}</span></p>
      <div class="row wrap">
        <button onclick={showTransfer}>📱 Transférer vers un autre appareil</button>
        <button class="danger" onclick={disableSync}>Désactiver sur cet appareil</button>
      </div>
      {#if transferQr}
        <p class="muted">Sur le téléphone, au premier lancement : « Récupérer depuis GitHub » → « Scanner le QR du PC ». Ce QR contient le jeton GitHub (pas ton mot de passe maître) : ne le montre à personne.</p>
        <div class="qr">{@html transferQr}</div>
        <div><button style="margin-top:8px" onclick={() => (transferQr = null)}>Masquer le QR code</button></div>
      {/if}
    {:else}
      <p class="muted">Seul le fichier chiffré est envoyé. Crée un dépôt <b>privé</b> dédié (ex. coffre-sync), puis un
        jeton « fine-grained » limité à ce dépôt avec la permission <i>Contents : Read and write</i>
        (GitHub → Settings → Developer settings → Personal access tokens).</p>
      <label for="repo">Dépôt (propriétaire/nom)</label>
      <input id="repo" bind:value={repo} placeholder="Orhuk44/coffre-sync" />
      <label for="path">Fichier</label>
      <input id="path" bind:value={path} />
      <label for="tok">Jeton</label>
      <input id="tok" type="password" bind:value={token} placeholder="github_pat_…" />
      <button class="primary" style="margin-top:12px" onclick={configureSync} disabled={syncBusy || !repo || !token}>{syncBusy ? "Connexion…" : "Activer la synchro"}</button>
    {/if}
    <details style="margin-top:14px">
      <summary>Coffre partagé (famille, couple, équipe)</summary>
      <p class="muted">Pour partager des mots de passe avec d'autres personnes sans leur ouvrir ton coffre personnel :</p>
      <ol class="muted">
        <li>Crée un coffre dédié (menu des coffres → « Nouveau coffre », par ex. « Famille ») avec un mot de passe à partager.</li>
        <li>Crée sur GitHub une organisation gratuite et un dépôt privé dedans ; invite les autres dans l'organisation. Chacun crée son propre jeton « fine-grained » pour ce dépôt (propriétaire : l'organisation).</li>
        <li>Active la synchro de ce coffre avec ce dépôt, puis envoie l'invitation ci-dessous. Donne le mot de passe du coffre de vive voix.</li>
      </ol>
      <p class="muted">Les modifications de chacun sont fusionnées entrée par entrée. Ton coffre personnel reste séparé.</p>
      {#if s.sync_repo}
        <button onclick={() => copyText(`Rejoins le coffre partagé « ${status?.vault_name ?? ""} » dans Coffre-fort : menu des coffres → Nouveau coffre → « Depuis GitHub ». Dépôt : ${s.sync_repo} ; fichier : ${s.sync_path} ; ton propre jeton GitHub ; le mot de passe du coffre (je te le donne de vive voix).`, "Invitation copiée")}>📋 Copier l'invitation</button>
      {/if}
    </details>
  </section>

  <section class="card" id="r-import">
    <h3>Import / export</h3>
    <p class="muted">Formats acceptés : fichier KeePass / KeePassXC (.kdbx), Chrome / Edge / Firefox (CSV), Bitwarden (CSV ou JSON non chiffré), KeePass (CSV ou XML), 1Password, LastPass, Dashlane, RoboForm, Proton Pass, CSV générique.</p>
    <div class="row wrap">
      <input bind:this={fileInput} type="file" accept=".csv,.json,.xml,.txt,.kdbx,text/*,application/json" style="display:none" onchange={doImport} />
      <button class="primary" onclick={() => fileInput.click()}>Importer un fichier…</button>
      {#if desktop}
        <button onclick={doBackup}>Sauvegarde chiffrée…</button>
        <button onclick={doExportCsv}>Exporter en CSV…</button>
        <button onclick={doExportCxf}>Exporter en CXF (standard)…</button>
      {/if}
    </div>
  </section>

  {#if desktop && backup}
    <section class="card">
      <h3>Sauvegardes automatiques</h3>
      <p class="muted">Une copie du fichier chiffré est faite chaque jour où tu utilises le coffre, dans le dossier de ton choix (OneDrive, clé USB, NAS…). Pour la restaurer : Récupérer → fichier de sauvegarde, avec ton mot de passe maître.</p>
      {#if backup.dir}
        <div class="row"><span class="mono grow small">{backup.dir}</span><button onclick={chooseBackupDir}>Changer</button></div>
        <label for="keep">Nombre de sauvegardes conservées</label>
        <select id="keep" bind:value={backup.keep} onchange={setBackupKeep}>
          {#each [7, 14, 30, 90] as n}<option value={n}>{n}</option>{/each}
        </select>
        <p class="muted small">Dernière sauvegarde : {fmt(backup.last)}</p>
        <div class="row wrap"><button onclick={backupNow}>Sauvegarder maintenant</button><button class="ghost" onclick={stopBackup}>Désactiver</button></div>
      {:else}
        <button class="primary" onclick={chooseBackupDir}>Choisir un dossier…</button>
      {/if}
    </section>
  {/if}

  {#if desktop}
    <section class="card">
      <h3>Windows</h3>
      <label class="row" style="color:var(--text);font-size:14px"><input type="checkbox" style="width:auto" bind:checked={autostart} onchange={toggleAutostart} /> Lancer Coffre-fort au démarrage de Windows</label>
      <label class="row" style="color:var(--text);font-size:14px"><input type="checkbox" style="width:auto" bind:checked={closeToTray} onchange={toggleCloseToTray} /> La croix réduit Coffre-fort dans la zone de notification (l'extension continue de remplir)</label>
      <p class="muted small">Pour quitter vraiment : clic droit sur l'icône de la zone de notification › Quitter.</p>
      <p class="muted">Raccourcis disponibles partout (clique dans une case puis appuie sur la combinaison voulue) :</p>
      <form class="keys" onsubmit={saveKeys}>
        <label for="k-quick">Afficher Coffre-fort et rechercher</label>
        <input id="k-quick" class="mono" value={keys.quick} onkeydown={(e) => captureKey(e, "quick")} readonly />
        <label for="k-auto">Saisie automatique dans l'application active (identifiant, Tab, mot de passe, Entrée)</label>
        <input id="k-auto" class="mono" value={keys.autotype} onkeydown={(e) => captureKey(e, "autotype")} readonly />
        <div class="row" style="margin-top:8px"><button class="primary">Enregistrer les raccourcis</button><button type="button" class="ghost" onclick={() => (keys = { quick: "Ctrl+Shift+Space", autotype: "Ctrl+Alt+A" })}>Valeurs par défaut</button></div>
      </form>
      <ul class="muted">
        <li><b>Clic sur l'icône</b> de la zone de notification : mini-fenêtre de recherche rapide (double-clic : fenêtre complète)</li>
      </ul>
      <p class="muted">Dans l'application : <b>Ctrl+K</b> palette de commandes (chercher, copier, ouvrir sans la souris), <b>Ctrl+A</b> tout sélectionner, <b>Suppr</b> mettre à la corbeille, <b>flèches</b> pour parcourir, <b>Espace</b> pour sélectionner, <b>Ctrl+F</b> rechercher, <b>Ctrl+N</b> nouvelle entrée, <b>Ctrl+L</b> verrouiller, <b>Ctrl+G</b> générateur, <b>Ctrl+,</b> réglages, <b>Échap</b> fermer le panneau ; sur une entrée ouverte, <b>Ctrl+B</b> copie l'identifiant, <b>Ctrl+C</b> (sans texte sélectionné) le mot de passe, <b>Ctrl+T</b> le code 2FA, <b>Ctrl+E</b> modifie.</p>
      {#if agent?.supported}
        <label class="row" style="color:var(--text);font-size:14px"><input type="checkbox" style="width:auto" checked={agent.enabled} onchange={toggleAgent} /> Agent SSH : utiliser les clés SSH du coffre avec ssh et git</label>
        <p class="muted small">{agent.enabled ? `${agent.keys} clé(s) disponible(s) quand le coffre est déverrouillé. ` : ""}Remplace l'agent OpenSSH de Windows : arrête d'abord le service « OpenSSH Authentication Agent ». Une notification s'affiche à chaque utilisation d'une clé.</p>
      {/if}
      <p class="muted">Le coffre se verrouille aussi quand Windows se verrouille ou sort de veille. Mode portable (clé USB) : place un fichier <span class="mono">portable.txt</span> à côté de l'exe, le coffre sera rangé dans un dossier <span class="mono">donnees</span> à côté.</p>
    </section>
  {/if}

  {#if desktop && bridge}
    <section class="card" id="r-extension">
      <h3>Extension navigateur</h3>
      <p class="muted">Installe l'extension (dossier <span class="mono">extension</span> du projet), puis colle ce jeton dans ses options. Elle ne fonctionne que si le coffre est déverrouillé.</p>
      {#if bridge.token}
        <div class="row"><span class="mono grow">{bridge.token}</span><button onclick={() => copyText(bridge.token, "Jeton copié")}>Copier</button></div>
      {/if}
      <button style="margin-top:10px" onclick={newToken}>{bridge.token ? "Régénérer le jeton" : "Créer un jeton d'appairage"}</button>
    </section>
  {/if}
  {#if desktop}
    <section class="card" id="r-cli">
      <h3>Outil en ligne de commande « coffre »</h3>
      <p class="muted">Pour les scripts et le terminal : télécharge <span class="mono">coffre.exe</span> depuis la page des versions et place-le dans un dossier du PATH. Exemples : <span class="mono">coffre get github</span>, <span class="mono">coffre totp banque</span>, <span class="mono">coffre run -e API_KEY=openai -- python script.py</span>. Chaque nouvelle session demande ton accord ici (15 minutes), et chaque secret lu est noté ci-dessous.</p>
      {#if cli}
        {#if cli.sessions.length}
          <p>🟢 Session active : {cli.sessions.join(", ")} <button class="danger" onclick={async () => { await call("cli_revoke"); refreshCli(); }}>Couper</button></p>
        {/if}
        <details>
          <summary>Journal des accès ({cli.log.length})</summary>
          {#each cli.log as l}
            <div class="small muted">{new Date(l.time).toLocaleString(loc())} · {l.client} · {l.entry ? `${l.entry} (${l.field})` : l.field}</div>
          {:else}
            <p class="muted small">Aucun accès pour l'instant.</p>
          {/each}
          {#if cli.log.length}<button class="ghost" style="margin-top:8px" onclick={async () => { await call("cli_log_clear"); refreshCli(); }}>Vider le journal</button>{/if}
        </details>
        <button class="ghost" onclick={refreshCli}>Actualiser</button>
      {/if}
    </section>
  {/if}
  <section class="card">
    <h3>À propos</h3>
    <p class="muted">Coffre-fort version <b>{version}</b>. L'app cherche les nouvelles versions au démarrage puis toutes les 6 heures, les télécharge et vérifie leur signature toute seule. Sur Windows (installé ou portable), la nouvelle version est utilisée au prochain démarrage ; sur Android, il suffit d'appuyer sur « Installer ». Ton coffre est conservé.</p>
    <label class="check"><input type="checkbox" bind:checked={majAuto} onchange={() => setAutoEnabled(majAuto)} /> Télécharger et préparer les mises à jour automatiquement</label>
    <div class="row wrap" style="margin-top:12px">
      {#if pending.version}
        <button class="primary" disabled={!!pending.busy} onclick={applyUpdate}>{pending.busy || (pending.mode === "android" ? `Installer la version ${pending.version}` : `Redémarrer sur la version ${pending.version}`)}</button>
      {:else}
        <button class="primary" disabled={!!updating} onclick={updateNow}>{updating || "Rechercher une mise à jour"}</button>
      {/if}
      <button onclick={() => call("open_releases")}>Page des versions</button>
      <button class="ghost" onclick={copyDiag}>Copier le journal de diagnostic</button>
    </div>
    <p class="muted small">Le journal ne contient que les erreurs rencontrées, jamais tes mots de passe : colle-le pour décrire un problème.</p>
  </section>
</div>
{/if}

<style>
  .stack { display: flex; flex-direction: column; gap: 14px; max-width: 680px; padding-bottom: 40px; }
  .stack h3 { margin-top: 0; }
  .qr { background: #fff; display: inline-block; padding: 10px; border-radius: 8px; }
  .qr :global(svg) { display: block; width: 220px; height: 220px; }
  .wrap { flex-wrap: wrap; }
  p { line-height: 1.5; }
  .lab { display: block; color: var(--muted); font-size: 12px; margin: 12px 0 5px; }
  .swatches { display: flex; gap: 10px; flex-wrap: wrap; }
  .sw { width: 30px; height: 30px; border-radius: 50%; padding: 0; background: var(--c); border: 2px solid transparent; }
  .sw.on { border-color: var(--text); box-shadow: 0 0 0 2px var(--bg2) inset; }
  .check { display: flex; gap: 8px; align-items: center; color: var(--text); font-size: 14px; margin-top: 12px; }
  .check input { width: auto; }
  .filepick { display: block; margin-top: 12px; cursor: pointer; color: var(--accent); font-size: 14px; }
</style>
