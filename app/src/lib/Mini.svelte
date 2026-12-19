<script>
  // Mini-fenêtre de la zone de notification : chercher un compte et copier
  // son identifiant, son mot de passe ou son code 2FA en deux touches.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { call, copy, notify, toast } from "../api.svelte.js";
  import ClipIndicator from "./ClipIndicator.svelte";
  import Logo from "./Logo.svelte";

  let status = $state(null);
  let bio = $state(null);
  let q = $state("");
  let entries = $state([]);
  let idx = $state(0);
  let input = $state();

  async function refresh() {
    try { status = await call("status"); } catch { status = null; }
    try { bio = await call("bio_status"); } catch { bio = null; }
    if (status?.unlocked) search();
  }
  async function search() {
    const query = q;
    try {
      const r = await call("list_entries", { query, kind: query ? "all" : "login" });
      if (query === q) entries = r.entries.slice(0, 40);
    } catch { status = await call("status"); }
  }
  $effect(() => { q; idx = 0; if (status?.unlocked) search(); });

  onMount(() => {
    refresh();
    const subs = [
      listen("mini-shown", () => { q = ""; refresh(); setTimeout(() => input?.focus(), 30); }),
      listen("vault-locked", refresh),
      listen("vault-changed", refresh),
    ];
    return () => subs.forEach((p) => p.then((f) => f()));
  });

  const hide = () => call("hide_mini");
  async function take(e, field, label) {
    if (await copy(e.id, field, label)) setTimeout(hide, 700);
  }
  async function unlockBio() {
    try { await call("unlock_bio"); await refresh(); } catch (x) { notify(x, "error"); }
  }
  function key(ev) {
    const mod = ev.ctrlKey || ev.metaKey;
    const e = entries[idx];
    if (ev.key === "Escape") { ev.preventDefault(); hide(); }
    else if (ev.key === "ArrowDown") { ev.preventDefault(); idx = Math.min(entries.length - 1, idx + 1); }
    else if (ev.key === "ArrowUp") { ev.preventDefault(); idx = Math.max(0, idx - 1); }
    else if (e && ev.key === "Enter") { ev.preventDefault(); take(e, mod ? "username" : "password", mod ? "Identifiant" : "Mot de passe"); }
    else if (e && mod && ev.key.toLowerCase() === "b") { ev.preventDefault(); take(e, "username", "Identifiant"); }
    else if (e && mod && ev.key.toLowerCase() === "t") { ev.preventDefault(); take(e, "totp", "Code 2FA"); }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && hide()} />

<div class="mini">
  <header class="row">
    <span class="brand">🛡️ Coffre-fort</span>
    <span class="grow"></span>
    <button class="icon ghost" title="Ouvrir la fenêtre principale" aria-label="Ouvrir la fenêtre principale" onclick={() => call("show_main")}>⤢</button>
    <button class="icon ghost" title="Fermer (Échap)" aria-label="Fermer" onclick={hide}>✕</button>
  </header>

  {#if !status}
    <p class="muted pad">Chargement…</p>
  {:else if !status.unlocked}
    <div class="locked">
      <div style="font-size:34px" aria-hidden="true">🔒</div>
      <p><b>{status.vault_name}</b> est verrouillé.</p>
      {#if bio?.enabled && bio.available}
        <button class="primary" onclick={unlockBio}>Déverrouiller avec {bio.label}</button>
      {/if}
      <button onclick={() => call("show_main")}>Déverrouiller dans la fenêtre principale</button>
    </div>
  {:else}
    <div class="search row">
      <span aria-hidden="true">🔍</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:this={input} bind:value={q} onkeydown={key} autofocus placeholder="Rechercher un compte…" aria-label="Rechercher un compte" autocomplete="off" />
    </div>
    <div class="list" role="listbox" aria-label="Comptes">
      {#each entries as e, i (e.id)}
        <div class="item" class:on={i === idx} role="option" aria-selected={i === idx} tabindex="-1" onmousemove={() => (idx = i)} onclick={() => take(e, "password", "Mot de passe")} onkeydown={() => {}}>
          <Logo title={e.title} url={e.url} small />
          <span class="grow txt"><b>{e.title}</b><span class="muted">{e.username}</span></span>
          <span class="acts">
            {#if e.username}<button class="icon ghost" title="Copier l'identifiant" aria-label="Copier l'identifiant de {e.title}" onclick={(x) => { x.stopPropagation(); take(e, "username", "Identifiant"); }}>👤</button>{/if}
            <button class="icon ghost" title="Copier le mot de passe" aria-label="Copier le mot de passe de {e.title}" onclick={(x) => { x.stopPropagation(); take(e, "password", "Mot de passe"); }}>🔑</button>
            {#if e.has_totp}<button class="icon ghost" title="Copier le code 2FA" aria-label="Copier le code 2FA de {e.title}" onclick={(x) => { x.stopPropagation(); take(e, "totp", "Code 2FA"); }}>⏱️</button>{/if}
          </span>
        </div>
      {:else}
        <p class="muted pad">Aucun compte trouvé.</p>
      {/each}
    </div>
    <footer class="muted">Entrée : mot de passe · Ctrl+Entrée : identifiant · Ctrl+T : 2FA</footer>
  {/if}
</div>
<ClipIndicator />
{#if toast.text}<div class="mtoast" role="alert">{toast.text}</div>{/if}

<style>
  :global(html.mini), :global(html.mini body) { background: var(--bg2); }
  .mini { height: 100%; display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 10px; overflow: hidden; background: var(--bg2); }
  header { padding: 8px 8px 8px 14px; border-bottom: 1px solid var(--line); -webkit-app-region: drag; app-region: drag; }
  header button { -webkit-app-region: no-drag; app-region: no-drag; }
  .brand { font-weight: 700; }
  .search { padding: 8px 12px; border-bottom: 1px solid var(--line); }
  .search input { border: none; background: transparent; padding: 6px 0; font-size: 15px; }
  .list { flex: 1; overflow-y: auto; padding: 4px; }
  .item { display: flex; gap: 10px; align-items: center; padding: 6px 8px; border-radius: 8px; cursor: pointer; }
  .item.on { background: color-mix(in srgb, var(--accent) 16%, transparent); }
  .txt { display: flex; flex-direction: column; min-width: 0; }
  .txt > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .txt .muted { font-size: 12px; }
  .acts { display: flex; opacity: .55; }
  .item.on .acts { opacity: 1; }
  .acts button { padding: 4px 6px; }
  .locked { flex: 1; display: flex; flex-direction: column; gap: 10px; align-items: center; justify-content: center; padding: 20px; text-align: center; }
  .pad { padding: 16px; text-align: center; }
  footer { font-size: 11px; padding: 6px 12px; border-top: 1px solid var(--line); }
  .mtoast { position: fixed; top: 50px; left: 10px; right: 10px; background: var(--bg3); border: 1px solid var(--danger); color: var(--danger); border-radius: 10px; padding: 8px 12px; }
</style>
