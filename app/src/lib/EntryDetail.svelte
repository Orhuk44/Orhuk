<script>
  import { onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { call, copy, copyText, notify } from "../api.svelte.js";
  import Strength from "./Strength.svelte";
  import { KINDS, IDENTITY_FIELDS, avatarColor, initial } from "./kinds.js";

  let { id, trashed = false, onEdit, onDeleted, onBack, onOpen } = $props();
  let entry = $state(null);
  let reveal = $state(false);
  let showHistory = $state(false);
  let code = $state(null);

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

  const fmt = (ms) => new Date(ms).toLocaleString("fr-FR", { dateStyle: "medium", timeStyle: "short" });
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
        <button class="danger" onclick={del}>🗑️ Corbeille</button>
      {/if}
    </div>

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
        <div class="k">{entry.kind === "ssh" ? "Utilisateur / hôte" : entry.kind === "card" ? "Titulaire" : "Identifiant"}</div>
        <div class="row"><span class="grow mono">{entry.username}</span><button class="icon" onclick={() => copy(id, "username", "Identifiant")}>Copier</button></div>
      </div>
    {/if}

    {#if entry.password && entry.kind !== "ssh"}
      <div class="field">
        <div class="k">{entry.kind === "card" ? "Numéro" : "Mot de passe"}</div>
        <div class="row">
          <span class="grow mono">{reveal ? entry.password : "•".repeat(Math.min(entry.password.length, 16))}</span>
          <button class="icon" onclick={() => (reveal = !reveal)}>{reveal ? "Masquer" : "Afficher"}</button>
          <button class="icon" onclick={() => copy(id, "password", "Mot de passe")}>Copier</button>
        </div>
        {#if entry.kind === "login"}<Strength password={entry.password} />{/if}
      </div>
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

    <p class="muted meta">Créé le {fmt(entry.created)} · modifié le {fmt(entry.modified)}</p>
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

<style>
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
  .hist { padding: 6px 10px; font-size: 13px; }
  @media (max-width: 760px) {
    .wrap { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
    .head { flex-wrap: wrap; }
  }
</style>
