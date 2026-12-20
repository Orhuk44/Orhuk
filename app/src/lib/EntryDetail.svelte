<script>
  import { onMount } from "svelte";
  import { ask, loc } from "./i18n.js";
  import { call, copy, copyText, notify } from "../api.svelte.js";
  import Strength from "./Strength.svelte";
  import ShareDialog from "./ShareDialog.svelte";
  import { KINDS, IDENTITY_FIELDS, FIELD_LABELS, avatarColor, initial } from "./kinds.js";

  let { id, trashed = false, onEdit, onDeleted, onBack, onOpen } = $props();
  let entry = $state(null);
  let reveal = $state(false);
  let showHistory = $state(false);
  let code = $state(null);
  let sharing = $state(false);

  onMount(() => {
    call("get_entry", { id }).then((e) => (entry = e)).catch((e) => notify(e, "error"));
    const t = setInterval(refreshCode, 1000);
    refreshCode();
    return () => clearInterval(t);
  });

  async function refreshCode() {
    if (entry && !entry.totp) return;
    try { code = await call("totp_code", { id }); } catch { code = null; }
  }

  async function deletePasskey(p) {
    if (!(await ask(`Supprimer la clé d'accès de ${p.rp_id} (${p.user_name || "compte"}) ? Tu ne pourras plus t'y connecter avec elle.`, { title: "Clé d'accès", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" }))) return;
    try {
      await call("passkey_delete", { id, credentialId: p.credential_id });
      entry = await call("get_entry", { id });
      notify("Clé d'accès supprimée");
    } catch (e) { notify(e, "error"); }
  }

  async function del() {
    await call("delete_entry", { id });
    notify("Mis à la corbeille");
    onDeleted();
  }
  async function restore() {
    await call("restore_entry", { id });
    notify("Restauré");
    onDeleted();
  }
  async function destroy() {
    if (await ask(`Supprimer définitivement « ${entry.title} » ?`, { title: "Confirmer", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" })) {
      await call("delete_forever", { id });
      notify("Supprimé définitivement");
      onDeleted();
    }
  }

  // Pièces jointes
  async function addAttachment(ev) {
    const file = ev.currentTarget.files?.[0]; ev.currentTarget.value = "";
    if (!file) return;
    const buf = new Uint8Array(await file.arrayBuffer());
    let bin = "";
    for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    try {
      await call("attachment_add", { id, name: file.name, mime: file.type || "application/octet-stream", dataBase64: btoa(bin) });
      entry = await call("get_entry", { id });
      notify("Pièce jointe ajoutée (chiffrée)");
    } catch (e) { notify(e, "error"); }
  }
  async function downloadAttachment(a) {
    const b64 = await call("attachment_get", { id, att: a.id });
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const url = URL.createObjectURL(new Blob([bytes], { type: a.mime }));
    const link = document.createElement("a");
    link.href = url; link.download = a.name; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  }
  // Aperçu des images et PDF sans les enregistrer sur le disque.
  let preview = $state(null); // { name, url, kind }
  const previewable = (a) => /^image\/(png|jpe?g|gif|webp|bmp)$/.test(a.mime) || (a.mime === "application/pdf" && !/Android/i.test(navigator.userAgent));
  async function openPreview(a) {
    try {
      const b64 = await call("attachment_get", { id, att: a.id });
      const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      closePreview();
      preview = { name: a.name, url: URL.createObjectURL(new Blob([bytes], { type: a.mime })), kind: a.mime === "application/pdf" ? "pdf" : "img" };
    } catch (e) { notify(e, "error"); }
  }
  function closePreview() {
    if (preview) URL.revokeObjectURL(preview.url);
    preview = null;
  }
  // Wi-Fi : QR code à scanner pour se connecter.
  let wifiQr = $state(null);
  async function showWifiQr() {
    try { wifiQr = wifiQr ? null : await call("wifi_qr", { id }); } catch (e) { notify(e, "error"); }
  }
  async function toggleArchive() {
    try {
      await call("entries_bulk", { ids: [id], action: entry.archived ? "unarchive" : "archive" });
      notify(entry.archived ? "Entrée sortie des archives" : "Entrée archivée : elle n'apparaît plus dans la recherche ni le remplissage");
      onDeleted();
    } catch (e) { notify(e, "error"); }
  }
  async function removeAttachment(a) {
    if (!(await ask(`Supprimer la pièce jointe « ${a.name} » ?`, { title: "Confirmer", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" }))) return;
    await call("attachment_remove", { id, att: a.id });
    entry = await call("get_entry", { id });
  }
  // Versions
  let showVersions = $state(false);
  async function restoreVersion(i) {
    if (!(await ask("Revenir à cette version ? La version actuelle restera dans l'historique.", { title: "Restaurer", kind: "info", okLabel: "Restaurer", cancelLabel: "Annuler" }))) return;
    await call("restore_version", { id, index: i });
    entry = await call("get_entry", { id });
    notify("Version restaurée");
  }
  const sizeFmt = (n) => (n > 1048576 ? `${(n / 1048576).toFixed(1)} Mo` : `${Math.max(1, Math.round(n / 1024))} Ko`);
  const expiry = $derived.by(() => {
    if (!entry?.expires_days) return null;
    const due = (entry.password_changed || entry.modified) + entry.expires_days * 86400000;
    const days = Math.round((due - Date.now()) / 86400000);
    return days;
  });

  const fmt = (ms) => new Date(ms).toLocaleString(loc(), { dateStyle: "medium", timeStyle: "short" });
  const href = (u) => (u.includes("://") ? u : `https://${u}`);
</script>

{#if entry}
  <div class="wrap">
    <div class="row head">
      <button class="icon ghost" onclick={onBack} aria-label="Fermer">✕</button>
      <div class="avatar" style="background:{avatarColor(entry.title)}">{initial(entry.title)}</div>
      <div class="grow" style="min-width:0">
        <h2>{entry.title}{#if entry.favorite} <span style="color:var(--warn)">★</span>{/if}</h2>
        <div class="muted" style="font-size:12px">{KINDS[entry.kind]?.label}{entry.folder ? ` · 📁 ${entry.folder}` : ""}</div>
      </div>
    </div>
    <div class="row" style="margin-bottom:14px;flex-wrap:wrap">
      {#if trashed}
        <button class="primary" onclick={restore}>↩ Restaurer</button>
        <button class="danger" onclick={destroy}>Supprimer définitivement</button>
      {:else}
        {#if entry.urls.length && (entry.kind === "login" || entry.kind === "bookmark")}
          <button class="primary" onclick={onOpen}>↗ Ouvrir{entry.kind === "login" ? " et remplir" : ""}</button>
        {/if}
        <button onclick={onEdit}>Modifier</button>
        <button onclick={() => (sharing = true)}>🔗 Partager</button>
        <button onclick={toggleArchive}>{entry.archived ? "📤 Désarchiver" : "📦 Archiver"}</button>
        <button class="danger" onclick={del}>🗑️ Corbeille</button>
      {/if}
    </div>

    {#if entry.passkeys?.length}
      <div class="field">
        <div class="k">Clés d'accès (passkeys)</div>
        {#each entry.passkeys as p}
          <div class="row"><span class="grow">🔑 {p.rp_id} · {p.user_name || p.user_display_name || "compte"} <span class="muted small">créée le {new Date(p.created).toLocaleDateString(loc())}</span></span>
          {#if !trashed}<button class="icon danger" onclick={() => deletePasskey(p)}>Supprimer</button>{/if}</div>
        {/each}
      </div>
    {/if}

    {#if entry.kind === "ssh"}
      {#if entry.ssh_public_key}
        <div class="field">
          <div class="k">Clé publique</div>
          <div class="row"><span class="grow mono small">{entry.ssh_public_key}</span><button class="icon" onclick={() => copyText(entry.ssh_public_key, "Clé publique copiée")}>Copier</button></div>
        </div>
      {/if}
      {#if entry.password}
        <div class="field">
          <div class="k">Clé privée</div>
          <div class="row"><span class="grow mono small">{reveal ? entry.password : "-----BEGIN … (masquée)"}</span>
          <button class="icon" onclick={() => (reveal = !reveal)}>{reveal ? "Masquer" : "Afficher"}</button>
          <button class="icon" onclick={() => copy(id, "password", "Clé privée")}>Copier</button></div>
        </div>
      {/if}
    {/if}

    {#if entry.identity}
      {#each IDENTITY_FIELDS.filter(([k]) => entry.identity[k]) as [k, l]}
        <div class="field">
          <div class="k">{l}</div>
          <div class="row"><span class="grow mono">{entry.identity[k]}</span><button class="icon" onclick={() => copyText(entry.identity[k], `${l} copié`)}>Copier</button></div>
        </div>
      {/each}
    {/if}

    {#if entry.username}
      <div class="field">
        <div class="k">{FIELD_LABELS[entry.kind]?.[0] ?? "Identifiant"}</div>
        <div class="row"><span class="grow mono">{entry.username}</span><button class="icon" onclick={() => copy(id, "username", "Identifiant")}>Copier</button></div>
      </div>
    {/if}

    {#if entry.password && entry.kind !== "ssh"}
      <div class="field">
        <div class="k">{entry.kind === "card" ? "Numéro" : FIELD_LABELS[entry.kind]?.[1] || "Mot de passe"}</div>
        <div class="row">
          <span class="grow mono">{reveal ? entry.password : "•".repeat(Math.min(entry.password.length, 16))}</span>
          <button class="icon" onclick={() => (reveal = !reveal)}>{reveal ? "Masquer" : "Afficher"}</button>
          <button class="icon" onclick={() => copy(id, "password", "Mot de passe")}>Copier</button>
        </div>
        {#if entry.kind === "login"}<Strength password={entry.password} />{/if}
      </div>
    {/if}

    {#if entry.kind === "wifi" && entry.username}
      <button onclick={showWifiQr}>{wifiQr ? "Masquer le QR code" : "📱 QR code de connexion"}</button>
      {#if wifiQr}<div class="qr">{@html wifiQr}</div><p class="muted small">Scanne-le avec l'appareil photo du téléphone pour rejoindre le réseau.</p>{/if}
    {/if}

    {#if entry.totp && code}
      <div class="field">
        <div class="k">Code 2FA</div>
        <div class="row">
          <span class="grow mono totp">{code.code.slice(0, 3)} {code.code.slice(3)}</span>
          <span class="muted">{code.remaining} s</span>
          <button class="icon" onclick={() => copy(id, "totp", "Code 2FA")}>Copier</button>
        </div>
        <div class="meter"><div style="width:{(code.remaining / code.period) * 100}%;background:var(--accent)"></div></div>
      </div>
    {/if}

    {#each entry.urls as u}
      <div class="field">
        <div class="k">Site</div>
        <div class="row"><a class="grow mono" href={href(u)} target="_blank" rel="noreferrer">{u}</a><button class="icon" onclick={() => copy(id, "url", "Adresse")}>Copier</button></div>
      </div>
    {/each}

    {#each entry.fields as f, i}
      <div class="field">
        <div class="k">{f.name}</div>
        <div class="row"><span class="grow mono">{f.hidden && !reveal ? "••••••" : f.value}</span><button class="icon" onclick={() => copy(id, `field:${i}`, f.name)}>Copier</button></div>
      </div>
    {/each}

    {#if entry.notes}
      <div class="field">
        <div class="k">Notes</div>
        <div class="notes">{entry.notes}</div>
      </div>
    {/if}

    {#if entry.tags.length}
      <div style="margin-top:14px">{#each entry.tags as t}<span class="tag">#{t}</span>{/each}</div>
    {/if}

    {#if expiry !== null}
      <p class="exp" style="color:{expiry < 0 ? 'var(--danger)' : expiry < 15 ? 'var(--warn)' : 'var(--muted)'}">
        {expiry < 0 ? `⏰ Mot de passe à changer depuis ${-expiry} jour(s)` : `⏰ Changement conseillé dans ${expiry} jour(s)`}
      </p>
    {/if}

    {#if !trashed}
      <h3>Pièces jointes</h3>
      {#each entry.attachments as a}
        <div class="row att">
          <span class="grow">📎 {a.name} <span class="muted">· {sizeFmt(a.size)}</span></span>
          {#if previewable(a)}<button class="icon" onclick={() => openPreview(a)}>Aperçu</button>{/if}
          <button class="icon" onclick={() => downloadAttachment(a)}>Enregistrer</button>
          <button class="icon ghost" onclick={() => removeAttachment(a)}>✕</button>
        </div>
      {/each}
      <label class="addatt">＋ Ajouter un fichier (5 Mo max.)<input type="file" onchange={addAttachment} hidden /></label>
    {/if}

    <p class="muted meta">Créé le {fmt(entry.created)} · modifié le {fmt(entry.modified)}</p>
    {#if entry.versions?.length && !trashed}
      <button class="ghost" onclick={() => (showVersions = !showVersions)}>Versions précédentes ({entry.versions.length})</button>
      {#if showVersions}
        {#each entry.versions as v, i}
          <div class="row hist"><span class="grow">{fmt(v.saved)} · {v.data.title}{v.data.username ? ` · ${v.data.username}` : ""}</span><button class="icon" onclick={() => restoreVersion(i)}>Restaurer</button></div>
        {/each}
      {/if}
    {/if}
    {#if entry.history.length}
      <button class="ghost" onclick={() => (showHistory = !showHistory)}>Historique des mots de passe ({entry.history.length})</button>
      {#if showHistory}
        {#each entry.history as h}
          <div class="row hist"><span class="grow mono">{reveal ? h.password : "••••••••"}</span><span class="muted">{fmt(h.changed)}</span></div>
        {/each}
      {/if}
    {/if}
  </div>
{/if}

{#if preview}
  <div class="modal-bg" role="presentation" onclick={closePreview}>
    <div class="modal card pv" role="dialog" aria-modal="true" aria-label={preview.name} onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && closePreview()} tabindex="-1">
      <div class="row"><b class="grow">{preview.name}</b><button class="icon ghost" onclick={closePreview} aria-label="Fermer">✕</button></div>
      {#if preview.kind === "img"}<img src={preview.url} alt={preview.name} />{:else}<iframe src={preview.url} title={preview.name}></iframe>{/if}
    </div>
  </div>
{/if}

{#if sharing && entry}
  <ShareDialog {entry} onClose={() => (sharing = false)} />
{/if}

<style>
  .qr { background: #fff; display: inline-block; padding: 10px; border-radius: 8px; margin-top: 10px; }
  .qr :global(svg) { display: block; width: 200px; height: 200px; }
  .pv { width: min(900px, 96vw); max-height: 92vh; display: flex; flex-direction: column; gap: 10px; }
  .pv img { max-width: 100%; max-height: 80vh; object-fit: contain; align-self: center; }
  .pv iframe { width: 100%; height: 80vh; border: 0; background: #fff; }
  .wrap { padding: 18px 22px 40px; }
  .head { margin-bottom: 14px; gap: 12px; }
  .head h2 { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .avatar { width: 44px; height: 44px; border-radius: 11px; display: grid; place-items: center; font-weight: 700; font-size: 19px; color: #fff; flex: none; }
  .field { background: var(--bg2); border: 1px solid var(--line); border-radius: var(--radius); padding: 10px 14px; margin-bottom: 8px; }
  .k { font-size: 12px; color: var(--muted); margin-bottom: 4px; }
  .small { font-size: 11px; white-space: pre-wrap; max-height: 120px; overflow: auto; }
  .totp { font-size: 22px; letter-spacing: .1em; color: var(--accent); }
  .notes { white-space: pre-wrap; user-select: text; line-height: 1.5; }
  a { color: var(--accent); text-decoration: none; }
  .meta { font-size: 12px; margin-top: 20px; }
  .exp { font-size: 13px; margin: 10px 0 0; }
  .att { background: var(--bg2); border: 1px solid var(--line); border-radius: 8px; padding: 6px 10px; margin-bottom: 6px; }
  .addatt { display: inline-block; color: var(--accent); cursor: pointer; font-size: 13px; margin: 4px 0; }
  .hist { padding: 6px 10px; font-size: 13px; }
  @media (max-width: 760px) {
    .wrap { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
    .head { flex-wrap: wrap; }
  }
</style>
