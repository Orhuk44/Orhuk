<script>
  import { onMount } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { call, copy, notify } from "../api.svelte.js";
  import Strength from "./Strength.svelte";

  let { id, onEdit, onDeleted, onBack } = $props();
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
    if (await ask(`Supprimer « ${entry.title} » ?`, { title: "Confirmer", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" })) {
      await call("delete_entry", { id });
      notify("Entrée supprimée");
      onDeleted();
    }
  }

  const fmt = (ms) => new Date(ms).toLocaleString("fr-FR", { dateStyle: "medium", timeStyle: "short" });
  const href = (u) => (u.includes("://") ? u : `https://${u}`);
</script>

{#if entry}
  <div class="wrap">
    <div class="row head">
      <button class="icon ghost back" onclick={onBack} aria-label="Retour">←</button>
      <h2 class="grow">{entry.title}{#if entry.favorite} <span style="color:var(--warn)">★</span>{/if}</h2>
      <button onclick={onEdit}>Modifier</button>
      <button class="danger" onclick={del}>Supprimer</button>
    </div>

    {#if entry.username}
      <div class="field">
        <div class="k">Identifiant</div>
        <div class="row"><span class="grow mono">{entry.username}</span><button class="icon" onclick={() => copy(id, "username", "Identifiant")}>Copier</button></div>
      </div>
    {/if}

    {#if entry.password}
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
  .wrap { padding: 22px 26px; max-width: 760px; }
  .head { margin-bottom: 14px; }
  .head h2 { margin: 0; overflow: hidden; text-overflow: ellipsis; }
  .back { display: none; }
  .field { background: var(--bg2); border: 1px solid var(--line); border-radius: var(--radius); padding: 10px 14px; margin-bottom: 8px; }
  .k { font-size: 12px; color: var(--muted); margin-bottom: 4px; }
  .totp { font-size: 22px; letter-spacing: .1em; color: var(--accent); }
  .notes { white-space: pre-wrap; user-select: text; line-height: 1.5; }
  a { color: var(--accent); text-decoration: none; }
  .meta { font-size: 12px; margin-top: 20px; }
  .hist { padding: 6px 10px; font-size: 13px; }
  @media (max-width: 760px) {
    .wrap { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
    .back { display: inline-block; font-size: 18px; }
    .head { flex-wrap: wrap; }
  }
</style>
