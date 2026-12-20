<script>
  import { onMount } from "svelte";
  import { call, notify, scanQr, qrFromFile } from "../api.svelte.js";
  import Strength from "./Strength.svelte";
  import { ask } from "./i18n.js";
  import { KINDS, IDENTITY_FIELDS, emptyIdentity, FIELD_LABELS, PRESET_FIELDS, HAS_CREDS } from "./kinds.js";

  let { id, kind = "login", folders = [], defaultFolder = "", onSaved, onCancel } = $props();
  let f = $state({ expires_days: 0, kind, title: "", username: "", password: "", urls: [""], notes: "", tags: [], folder: defaultFolder, totp: "", favorite: false, fields: [], identity: emptyIdentity(), ssh_public_key: "" });
  let tagText = $state("");
  let show = $state(false);
  let err = $state("");

  onMount(async () => {
    if (id) {
      const e = await call("get_entry", { id });
      f = { ...e, expires_days: e.expires_days ?? 0, urls: e.urls.length ? e.urls : [""], totp: e.totp ?? "", identity: { ...emptyIdentity(), ...(e.identity ?? {}) }, ssh_public_key: e.ssh_public_key ?? "" };
      tagText = e.tags.join(", ");
    }
  });

  // Champs proposés d'office selon la catégorie (carte : expiration et code
  // utilisés par l'extension ; Wi-Fi : sécurité pour le QR code…).
  $effect(() => {
    if (f.kind === "card") {
      if (!f.fields.some((x) => /expir/i.test(x.name))) f.fields.push({ name: "Expiration (MM/AA)", value: "", hidden: false });
      if (!f.fields.some((x) => /cvc|cvv|sécurité|cryptogramme/i.test(x.name))) f.fields.push({ name: "Code de sécurité", value: "", hidden: true });
      return;
    }
    for (const [name, hidden] of PRESET_FIELDS[f.kind] || []) {
      const key = name.split(" (")[0].toLowerCase();
      if (!f.fields.some((x) => x.name.toLowerCase().startsWith(key))) f.fields.push({ name, value: "", hidden });
    }
  });
  const presetNames = $derived((PRESET_FIELDS[f.kind] || []).map(([n]) => n));
  // Entrée incomplète (comme 1Password) : prévenir sans bloquer.
  const missing = $derived.by(() => {
    if (f.kind !== "login") return [];
    const m = [];
    if (!f.urls.some((u) => u.trim())) m.push("le site web");
    if (!f.username.trim()) m.push("l'identifiant");
    if (!f.password) m.push("le mot de passe");
    return m;
  });

  let desktop = $state(true);
  onMount(async () => (desktop = await call("is_desktop")));
  function applyOtp(t) {
    if (!t?.startsWith("otpauth://")) { err = "Ce QR code n'est pas un code 2FA (otpauth://)"; return; }
    f.totp = t; err = "";
    notify("Clé 2FA ajoutée");
  }
  async function scanOtp() { try { applyOtp(await scanQr()); } catch (x) { err = x; } }
  async function otpFromImage(ev) {
    const file = ev.currentTarget.files?.[0]; ev.currentTarget.value = "";
    if (file) try { applyOtp(await qrFromFile(file)); } catch (x) { err = x; }
  }

  async function gen() {
    f.password = await call("generate_password", {
      options: { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: true },
      remember: true,
    });
    show = true;
  }

  // Alias e-mail pour ce site (service configuré dans les Réglages).
  let aliasBusy = $state(false);
  async function makeAlias() {
    aliasBusy = true;
    try {
      f.username = await call("alias_create", { site: f.urls.find((u) => u.trim()) || f.title });
      notify("Alias e-mail créé");
    } catch (x) { err = x; } finally { aliasBusy = false; }
  }
  async function genSsh() {
    if (f.password && !(await ask("Remplacer la clé actuelle par une nouvelle ?", { title: "Clé SSH", kind: "warning", okLabel: "Remplacer", cancelLabel: "Annuler" }))) return;
    try {
      const k = await call("ssh_generate", { comment: f.username || f.title });
      f.password = k.private_key;
      f.ssh_public_key = k.public_key;
      notify("Nouvelle clé Ed25519 créée : copie la clé publique sur le serveur");
    } catch (x) { err = x; }
  }

  async function save(e) {
    e.preventDefault();
    err = "";
    const input = {
      kind: f.kind,
      title: f.title,
      username: HAS_CREDS.includes(f.kind) ? f.username : "",
      password: HAS_CREDS.includes(f.kind) ? f.password : "",
      ssh_public_key: f.kind === "ssh" ? f.ssh_public_key : "",
      expires_days: f.kind === "login" ? Number(f.expires_days) || 0 : 0,
      urls: ["login", "bookmark"].includes(f.kind) ? f.urls.map((u) => u.trim()).filter(Boolean) : [],
      folder: f.folder,
      identity: f.kind === "identity" ? f.identity : null,
      notes: f.notes,
      tags: tagText.split(",").map((t) => t.trim()).filter(Boolean),
      totp: f.kind === "login" ? f.totp.trim() || null : null,
      favorite: f.favorite,
      fields: f.fields.filter((x) => x.name.trim() && (x.value.trim() || !(f.kind === "card" ? /expir|sécurité/i.test(x.name) : presetNames.includes(x.name)))),
    };
    try {
      const newId = await call("save_entry", { id, input });
      notify(id ? "Entrée modifiée" : "Entrée ajoutée");
      onSaved(newId);
    } catch (x) {
      err = x;
    }
  }
</script>

<form class="wrap" onsubmit={save}>
  <h2>{KINDS[f.kind]?.icon} {id ? "Modifier" : "Nouveau"} : {KINDS[f.kind]?.label}</h2>
  {#if !id}
    <div class="row kinds">
      {#each Object.entries(KINDS) as [k, d]}
        <button type="button" class:primary={f.kind === k} onclick={() => (f.kind = k)} title={d.label}>{d.icon}</button>
      {/each}
    </div>
  {/if}

  <label for="title">Titre *</label>
  <!-- svelte-ignore a11y_autofocus -->
  <input id="title" bind:value={f.title} required autofocus />

  {#if f.kind === "identity"}
    <div class="grid2">
      {#each IDENTITY_FIELDS as [k, l]}
        <div class:wide={k === "address1" || k === "address2"}>
          <label for="id-{k}">{l}</label>
          <input id="id-{k}" bind:value={f.identity[k]} type={k === "email" ? "email" : k === "birth_date" ? "date" : "text"} />
        </div>
      {/each}
    </div>
  {/if}

  {#if f.kind === "ssh"}
    <label for="sshuser">Utilisateur / hôte (ex. moi@serveur.fr)</label>
    <input id="sshuser" bind:value={f.username} autocomplete="off" />
    <button type="button" style="margin-top:10px" onclick={genSsh}>🎲 Générer une nouvelle clé Ed25519</button>
    <label for="sshpub">Clé publique</label>
    <textarea id="sshpub" class="mono" rows="3" bind:value={f.ssh_public_key} placeholder="ssh-ed25519 AAAA…"></textarea>
    <label for="sshpriv">Clé privée</label>
    <textarea id="sshpriv" class="mono" rows="6" bind:value={f.password} placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" autocomplete="off"></textarea>
    <p class="muted" style="font-size:12px">Si la clé a une phrase de passe, ajoute un champ personnalisé masqué nommé « Phrase de passe » (utile pour l'agent SSH).</p>
  {/if}

  {#if HAS_CREDS.includes(f.kind) && f.kind !== "ssh"}
    <label for="user">{FIELD_LABELS[f.kind][0]}</label>
    <div class="row">
      <input id="user" class="grow" bind:value={f.username} autocomplete="off" />
      {#if f.kind === "login"}<button type="button" class="icon" onclick={makeAlias} disabled={aliasBusy} title="Créer une adresse jetable (SimpleLogin / addy.io)">✉️ Alias</button>{/if}
    </div>
    {#if FIELD_LABELS[f.kind][1]}
      <label for="pass">{FIELD_LABELS[f.kind][1]}</label>
      <div class="row">
        <input id="pass" class="grow mono" type={show ? "text" : "password"} bind:value={f.password} autocomplete="off" />
        <button type="button" class="icon" onclick={() => (show = !show)}>{show ? "Masquer" : "Afficher"}</button>
        {#if f.kind === "login" || f.kind === "wifi"}<button type="button" class="icon" onclick={gen}>🎲 Générer</button>{/if}
      </div>
      {#if f.kind === "login" || f.kind === "wifi"}<Strength password={f.password} />{/if}
    {/if}
  {/if}

  {#if f.kind === "login" || f.kind === "bookmark"}
    <label for="url0">{f.kind === "bookmark" ? "Adresse" : "Sites"}</label>
    {#each f.urls as _, i}
      <div class="row" style="margin-bottom:6px">
        <input id="url{i}" class="grow" bind:value={f.urls[i]} placeholder="https://exemple.fr" />
        {#if f.urls.length > 1}<button type="button" class="icon ghost" onclick={() => f.urls.splice(i, 1)}>✕</button>{/if}
      </div>
    {/each}
    <button type="button" class="ghost" onclick={() => f.urls.push("")}>+ Ajouter un site</button>
  {/if}

  {#if f.kind === "login"}
    <label for="totp">Clé 2FA (TOTP) : secret base32, lien otpauth:// ou steam://secret pour Steam Guard</label>
    <div class="row">
      <input id="totp" class="mono grow" bind:value={f.totp} placeholder="JBSWY3DPEHPK3PXP" autocomplete="off" />
      {#if !desktop}<button type="button" class="icon" onclick={scanOtp} title="Scanner le QR code">📷</button>{/if}
      <label class="filebtn" title="Lire le QR code d'une capture d'écran">🖼️<input type="file" accept="image/*" onchange={otpFromImage} hidden /></label>
    </div>
  {/if}

  <label for="fields">Champs personnalisés</label>
  {#each f.fields as fld, i}
    <div class="row" style="margin-bottom:6px">
      <input style="width:35%" bind:value={fld.name} placeholder="Nom" />
      <input class="grow" type={fld.hidden ? "password" : "text"} bind:value={fld.value} placeholder="Valeur" />
      <button type="button" class="icon ghost" title="Masquer la valeur" onclick={() => (fld.hidden = !fld.hidden)}>{fld.hidden ? "🙈" : "👁"}</button>
      <button type="button" class="icon ghost" onclick={() => f.fields.splice(i, 1)}>✕</button>
    </div>
  {/each}
  <button id="fields" type="button" class="ghost" onclick={() => f.fields.push({ name: "", value: "", hidden: false })}>+ Ajouter un champ</button>

  <label for="notes">Notes (chiffrées)</label>
  <textarea id="notes" bind:value={f.notes} rows="5"></textarea>

  {#if f.kind === "login"}
    <label for="exp">Rappel de changement du mot de passe</label>
    <select id="exp" bind:value={f.expires_days}>
      {#each [[0, "Aucun"], [30, "Tous les mois"], [90, "Tous les 3 mois"], [180, "Tous les 6 mois"], [365, "Tous les ans"]] as [v, l]}<option value={v}>{l}</option>{/each}
    </select>
  {/if}

  <label for="folder">Dossier (ex. Travail/Banque)</label>
  <input id="folder" list="folders" bind:value={f.folder} placeholder="Aucun" />
  <datalist id="folders">{#each folders as d}<option value={d}></option>{/each}</datalist>

  <label for="tags">Tags (séparés par des virgules)</label>
  <input id="tags" bind:value={tagText} placeholder="perso, banque" />

  <label class="row" style="color:var(--text);margin-top:14px">
    <input type="checkbox" style="width:auto" bind:checked={f.favorite} /> Favori
  </label>

  {#if missing.length}
    <div class="incomplete" role="status">⚠️ Entrée incomplète : il manque {missing.join(", ")}. Tu peux enregistrer quand même, mais le remplissage automatique en a besoin.</div>
  {/if}
  {#if err}<div class="error">{err}</div>{/if}
  <div class="row" style="margin-top:20px">
    <button class="primary">Enregistrer</button>
    <button type="button" onclick={onCancel}>Annuler</button>
  </div>
</form>

<style>
  .wrap { padding: 22px 24px 40px; }
  .filebtn { margin: 0; color: var(--text); font-size: 14px; background: var(--bg3); border: 1px solid var(--line); border-radius: 8px; padding: 6px 10px; cursor: pointer; }
  .incomplete { margin-top: 16px; padding: 10px 12px; border: 1px solid var(--warn); border-radius: 10px; font-size: 13px; line-height: 1.4; }
  .kinds button { font-size: 18px; padding: 6px 12px; }
  .grid2 { display: grid; grid-template-columns: 1fr 1fr; gap: 0 10px; }
  .grid2 .wide { grid-column: 1 / 3; }
  @media (max-width: 760px) {
    .wrap { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
  }
</style>
